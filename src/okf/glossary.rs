use super::{Document, diagnostic};
use serde_json::Value;
use std::collections::BTreeMap;

struct Row<'a> {
    path: &'a str,
    line: usize,
    scope: String,
    usage: String,
    target: String,
}

fn overlaps(a: &str, b: &str) -> bool {
    a == b
        || matches!(a, "series" | "global")
        || matches!(b, "series" | "global")
        || a.strip_prefix(b).is_some_and(|s| s.starts_with('/'))
        || b.strip_prefix(a).is_some_and(|s| s.starts_with('/'))
}

pub(super) fn check(
    docs: &[Document<'_>],
    language_tag: Option<&str>,
    errors: &mut Vec<Value>,
    warnings: &mut Vec<Value>,
) {
    let mut rows: BTreeMap<_, Vec<Row<'_>>> = BTreeMap::new();
    for doc in docs
        .iter()
        .filter(|d| !d.reserved() && d.kind() == Some("Subtitle Glossary"))
    {
        let mut header = None;
        let mut separator = false;
        let path = doc.path;
        let mut in_comment = false;
        for (i, line) in doc.body.lines().enumerate() {
            let n = doc.body_line + i;
            if line.trim_start().starts_with("<!--") {
                in_comment = true;
            }
            if in_comment {
                in_comment = !line.contains("-->");
                continue;
            }
            let Some(cells) = parse_row(line) else {
                if header.is_some() && !line.trim().is_empty() && line.contains('|') {
                    errors.push(diagnostic(
                        path,
                        n,
                        "Use leading and trailing pipes for glossary rows.",
                    ));
                }
                continue;
            };
            let cells: Vec<_> = cells.iter().map(|s| s.trim()).collect();
            if cells.len() != 6 {
                errors.push(diagnostic(path, n, "Expected six glossary columns."));
                continue;
            }
            if cells[0] == "Source language"
                && cells[1] == "Source form"
                && cells[3..] == ["Scope", "Usage", "Evidence"]
            {
                if language_tag.is_some_and(|t| !t.eq_ignore_ascii_case(cells[2])) {
                    errors.push(diagnostic(
                        path,
                        n,
                        "The glossary target language differs from the project language directory.",
                    ));
                } else if cells[2].is_empty() {
                    errors.push(diagnostic(path, n, "Missing target language."));
                }
                header = Some((n, cells[2].to_ascii_lowercase()));
                separator = false;
                continue;
            }
            let Some((header_line, language)) = &header else {
                continue;
            };
            if !separator {
                separator = true;
                if n == header_line + 1
                    && cells.iter().all(|s| {
                        let t = s.trim_matches(':');
                        !t.is_empty() && t.bytes().all(|c| c == b'-')
                    })
                {
                    continue;
                }
                errors.push(diagnostic(path, n, "Missing Markdown separator row."));
            }
            if cells[..4].iter().any(|s| s.is_empty()) {
                errors.push(diagnostic(
                    path,
                    n,
                    "Source language, source form, target, and scope are required.",
                ));
                continue;
            }
            if doc.status() != "stable" {
                continue;
            }
            let key = (
                language.clone(),
                cells[0].to_ascii_lowercase(),
                cells[1].to_owned(),
            );
            let entries = rows.entry(key).or_default();
            let row = Row {
                path,
                line: n,
                scope: cells[3].to_lowercase(),
                usage: cells[4].to_owned(),
                target: cells[2].to_owned(),
            };
            let mut possible = None;
            for old in entries.iter() {
                let location = || format!("{}:{}", old.path, old.line);
                if old.scope == row.scope && old.usage == row.usage {
                    if old.target == row.target {
                        warnings.push(diagnostic(
                            path,
                            n,
                            format!("Duplicate mapping at {}.", location()),
                        ));
                    } else {
                        errors.push(diagnostic(
                            path,
                            n,
                            format!("Conflicting translation at {}.", location()),
                        ));
                    }
                    possible = None;
                    break;
                }
                if old.target != row.target && overlaps(&old.scope, &row.scope) {
                    possible = Some(old);
                }
            }
            if let Some(old) = possible {
                warnings.push(diagnostic(
                    path,
                    n,
                    format!(
                        "Check overlapping scopes or senses at {}:{}.",
                        old.path, old.line
                    ),
                ));
            }
            entries.push(row);
        }
        if header.is_none() {
            errors.push(diagnostic(
                path,
                doc.body_line,
                "Missing glossary table header.",
            ));
        } else if !separator {
            errors.push(diagnostic(
                path,
                doc.body_line,
                "Missing Markdown separator row.",
            ));
        }
    }
}

fn parse_row(line: &str) -> Option<Vec<String>> {
    let s = line.trim();
    if s.len() < 2 || !s.starts_with('|') || !s.ends_with('|') {
        return None;
    }
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = s[1..s.len() - 1].chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            current.push('|');
            chars.next();
        } else if ch == '|' {
            cells.push(current);
            current = String::new();
        } else {
            current.push(ch);
        }
    }
    cells.push(current);
    Some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(files: &BTreeMap<String, String>, errors: &mut Vec<Value>, warnings: &mut Vec<Value>) {
        let docs: Vec<_> = files
            .iter()
            .map(|(p, t)| crate::okf::parse_document(p, t).unwrap())
            .collect();
        super::check(&docs, None, errors, warnings);
    }
    fn doc(rows: &str) -> String {
        format!(
            "---\ntype: Subtitle Glossary\n---\n\n# Glossary — pt-BR\n\n| Source language | Source form | pt-BR | Scope | Usage | Evidence |\n| --- | --- | --- | --- | --- | --- |\n{rows}"
        )
    }
    #[test]
    fn ignores_other_document_types() {
        let files = BTreeMap::from([("x.md".into(), "---\ntype: Other\n---\nno table".into())]);
        let (mut e, mut w) = (vec![], vec![]);
        check(&files, &mut e, &mut w);
        assert!(e.is_empty() && w.is_empty());
    }
    #[test]
    fn accepts_escaped_pipe_and_other_target_tag() {
        let files = BTreeMap::from([(
            "x.md".into(),
            doc("| ja | A\\|B | xyz | arc: First | name | ep 1 |\n"),
        )]);
        let (mut e, mut w) = (vec![], vec![]);
        check(&files, &mut e, &mut w);
        assert!(e.is_empty() && w.is_empty());
    }
    #[test]
    fn reports_same_scope_translation_conflict() {
        let files = BTreeMap::from([(
            "x.md".into(),
            doc("| ja | K | X | series | name | ep 1 |\n| ja | K | Y | series | name | ep 2 |\n"),
        )]);
        let (mut e, mut w) = (vec![], vec![]);
        check(&files, &mut e, &mut w);
        assert_eq!(e.len(), 1);
        assert_eq!(w.len(), 0);
    }
    #[test]
    fn checks_overlapping_scopes_across_files() {
        let files = BTreeMap::from([
            ("one.md".into(), doc("| ja | K | A | season | name | |\n")),
            (
                "two.md".into(),
                doc("| ja | K | B | season/arc | name | |\n| en | K | C | season | name | |\n"),
            ),
        ]);
        let (mut e, mut w) = (vec![], vec![]);
        check(&files, &mut e, &mut w);
        assert!(e.is_empty());
        assert_eq!(w.len(), 1);
        assert_eq!(w[0]["path"], "two.md");
    }
    #[test]
    fn warns_on_duplicate_rows() {
        let files = BTreeMap::from([(
            "x.md".into(),
            doc("| ja | K | X | series | name | ep 1 |\n| ja | K | X | series | name | ep 1 |\n"),
        )]);
        let (mut e, mut w) = (vec![], vec![]);
        check(&files, &mut e, &mut w);
        assert!(e.is_empty());
        assert_eq!(w.len(), 1);
    }
    #[test]
    fn detects_missing_separator() {
        let raw = "---\ntype: Subtitle Glossary\n---\n| Source language | Source form | pt-BR | Scope | Usage | Evidence |\n| ja | K | X | series | name | ep 1 |";
        let files = BTreeMap::from([("x.md".into(), raw.into())]);
        let (mut e, mut w) = (vec![], vec![]);
        check(&files, &mut e, &mut w);
        assert!(
            e.iter()
                .any(|v| v["message"].as_str().unwrap().contains("separator"))
        );
    }
}

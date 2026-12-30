use super::{Document, Report, diagnostic};
use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Parser, Tag};
use serde_yaml_ng::Value;
use std::collections::BTreeSet;

// Resolve URI paths against the in-memory inventory. Never open a link target.
fn local_target(source: &str, uri: &str) -> Option<String> {
    let raw = uri.split(['?', '#']).next()?;
    if raw.is_empty() || raw.starts_with("//") || raw.split('/').next()?.contains(':') {
        return None;
    }
    let decoded = percent_decode_str(raw).decode_utf8().ok()?;
    let mut parts = Vec::new();
    if !decoded.starts_with('/') {
        parts.extend(source.split('/'));
        parts.pop();
    }
    for part in decoded.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

fn resources(metadata: &Value) -> Vec<&str> {
    let mut links = Vec::new();
    for name in ["resource", "computation", "superseded_by"] {
        if let Some(value) = metadata.get(name).and_then(Value::as_str) {
            links.push(value);
        }
    }
    for name in ["executor", "attester", "sources"] {
        if let Some(field) = metadata.get(name) {
            for item in field
                .as_sequence()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(field))
            {
                if let Some(value) = item.get("resource").and_then(Value::as_str) {
                    links.push(value);
                }
            }
        }
    }
    links
}

fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return false;
    }
    let year = s[..4].parse::<u32>().unwrap();
    let month = s[5..7].parse::<u32>().unwrap();
    let day = s[8..].parse::<u32>().unwrap();
    let max = match month {
        2 if year.is_multiple_of(400) || (year.is_multiple_of(4) && !year.is_multiple_of(100)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=max).contains(&day)
}

pub(super) fn check(docs: &[Document<'_>], paths: &BTreeSet<String>, report: &mut Report) {
    for doc in docs {
        let path = doc.path;
        let base = path.rsplit('/').next().unwrap();
        if doc.reserved() && path != "index.md" && doc.body_line > 1 {
            report.errors.push(diagnostic(
                path,
                1,
                "Only the root index can have frontmatter among reserved files.",
            ));
        }
        if path == "index.md"
            && let Some(version) = doc.metadata.get("okf_version")
            && version.as_str() != Some("0.3")
        {
            report.warnings.push(diagnostic(
                path,
                2,
                "Expected okf_version as the quoted string 0.3. Applied OKF 0.3 checks.",
            ));
        }
        if base == "log.md" {
            let mut previous = None;
            for (i, line) in doc.body.lines().enumerate() {
                if let Some(date) = line.strip_prefix("## ").map(str::trim) {
                    if !valid_date(date) || previous.is_some_and(|prev: &str| date > prev) {
                        report.errors.push(diagnostic(
                            path,
                            doc.body_line + i,
                            "Use YYYY-MM-DD log headings in descending order.",
                        ));
                    }
                    previous = Some(date);
                }
            }
            if previous.is_none() && !doc.body.trim().is_empty() {
                report.errors.push(diagnostic(
                    path,
                    doc.body_line,
                    "Missing dated log section.",
                ));
            }
        }
        if !matches!(doc.status(), "stable" | "draft" | "deprecated") {
            report.warnings.push(diagnostic(
                path,
                2,
                "Unknown status. Do not treat this entry as stable.",
            ));
        }
        let mut inspect = |uri: &str, line| {
            if let Some(target) = local_target(path, uri)
                && !target.is_empty()
                && !paths.contains(&target)
            {
                report.warnings.push(diagnostic(
                    path,
                    line,
                    format!("Unresolved local reference: {uri}"),
                ));
            }
        };
        for uri in resources(&doc.metadata) {
            inspect(uri, 2);
        }
        let mut heading = false;
        let mut cursor = 0;
        let mut line = doc.body_line;
        for (event, span) in Parser::new(doc.body).into_offset_iter() {
            match event {
                Event::Start(Tag::Heading { .. }) => heading = true,
                Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                    line += doc.body[cursor..span.start]
                        .bytes()
                        .filter(|b| *b == b'\n')
                        .count();
                    cursor = span.start;
                    inspect(&dest_url, line);
                }
                _ => (),
            }
        }
        if base == "index.md" && !heading {
            report.errors.push(diagnostic(
                path,
                doc.body_line,
                "An OKF index needs a section heading.",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolve_relative_and_bundle_paths() {
        assert_eq!(
            local_target("arc/term.md", "../a%20b.md#part").unwrap(),
            "a b.md"
        );
        assert_eq!(local_target("arc/term.md", "/a.md").unwrap(), "a.md");
        assert_eq!(local_target("arc/term.md", "a.md").unwrap(), "arc/a.md");
        for uri in [
            "https://example.org/a",
            "/../secret",
            "%2E%2E/out",
            "file:///tmp",
            "#section",
        ] {
            assert!(local_target("a.md", uri).is_none());
        }
    }
    #[test]
    fn reserved_files_and_broken_links() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        std::fs::write(
            root.join("index.md"),
            "---\nokf_version: \"0.3\"\n---\n# Index\n- [Term](missing.md)",
        )
        .unwrap();
        let report = crate::okf::validate(root).unwrap();
        assert_eq!(report["valid"], true);
        assert_eq!(report["bundle_version"], "0.3");
        assert_eq!(report["warnings"].as_array().unwrap().len(), 1);
        std::fs::write(root.join("log.md"), "## 2026-02-29\n- Invalid date").unwrap();
        assert_eq!(crate::okf::validate(root).unwrap()["valid"], false);
    }
}

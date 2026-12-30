//! Read-only OKF 0.3 support for the Aegisub MCP server.
use serde_json::{Value as JsonValue, json};
use serde_yaml_ng::Value as YamlValue;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path};

mod checks;
mod glossary;

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;

struct Document<'a> {
    path: &'a str,
    text: &'a str,
    metadata: YamlValue,
    body: &'a str,
    body_line: usize,
}

impl Document<'_> {
    fn kind(&self) -> Option<&str> {
        self.metadata
            .get("type")?
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty())
    }
    fn status(&self) -> &str {
        match self.metadata.get("status") {
            None | Some(YamlValue::Null) => "stable",
            Some(YamlValue::String(s)) if s.is_empty() => "stable",
            Some(YamlValue::Sequence(s)) if s.is_empty() => "stable",
            Some(value) => value.as_str().unwrap_or("unknown"),
        }
    }
    fn reserved(&self) -> bool {
        matches!(self.path.rsplit('/').next(), Some("index.md" | "log.md"))
    }
}

fn diagnostic(path: &str, line: usize, message: impl Into<String>) -> JsonValue {
    json!({"path": path, "line": line, "message": message.into()})
}

fn parse_document<'a>(path: &'a str, text: &'a str) -> Result<Document<'a>, JsonValue> {
    let mut doc = Document {
        path,
        text,
        metadata: YamlValue::Null,
        body: text,
        body_line: 1,
    };
    if text.lines().next() != Some("---") {
        return Ok(doc);
    }
    let mut lines = text.split_inclusive('\n');
    let start = lines.next().unwrap().len();
    let mut end = start;
    for (i, line) in lines.enumerate() {
        if line.lines().next() == Some("---") {
            let yaml = &text[start..end];
            doc.metadata = serde_yaml_ng::from_str(yaml).map_err(|e| {
                diagnostic(
                    path,
                    e.location().map_or(2, |l| l.line() + 1),
                    format!("Invalid YAML frontmatter: {e}"),
                )
            })?;
            if !doc.metadata.is_mapping() {
                return Err(diagnostic(path, 2, "Frontmatter must be a YAML mapping"));
            }
            doc.body = &text[end + line.len()..];
            doc.body_line = i + 3;
            return Ok(doc);
        }
        end += line.len();
    }
    Err(diagnostic(path, 1, "Frontmatter has no closing --- line"))
}

fn is_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn walk(root: &Path) -> Result<Bundle, String> {
    if !root.is_absolute() {
        return Err("OKF root must be an absolute path".into());
    }
    if root
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("OKF root must not contain ..".into());
    }
    let metadata = fs::symlink_metadata(root).map_err(|e| format!("Cannot read OKF root: {e}"))?;
    if !metadata.is_dir() || is_reparse(&metadata) {
        return Err("OKF root must be a regular directory, not a link".into());
    }
    let root = fs::canonicalize(root).map_err(|e| format!("Cannot resolve OKF root: {e}"))?;
    let mut files = BTreeMap::new();
    let mut paths = BTreeSet::new();
    let mut stack = vec![root.clone()];
    let mut total = 0u64;
    while let Some(directory) = stack.pop() {
        let mut entries = fs::read_dir(&directory)
            .map_err(|e| format!("Cannot read {}: {e}", directory.display()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Cannot enumerate OKF directory: {e}"))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries.into_iter().rev() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
            if is_reparse(&metadata) {
                continue;
            }
            let relative = path
                .strip_prefix(&root)
                .map_err(|_| "OKF path escaped root")?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            paths.insert(relative.clone());
            if metadata.is_dir() {
                stack.push(path);
                continue;
            }
            if !metadata.is_file() || path.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            if metadata.len() > MAX_FILE_BYTES
                || total.saturating_add(metadata.len()) > MAX_TOTAL_BYTES
            {
                return Err(format!(
                    "OKF input exceeds size limit at {}",
                    path.display()
                ));
            }
            total += metadata.len();
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("Cannot read UTF-8 Markdown file {relative}: {e}"))?;

            files.insert(relative, text);
        }
    }
    Ok(Bundle { files, paths })
}

struct Bundle {
    files: BTreeMap<String, String>,
    paths: BTreeSet<String>,
}

#[derive(Default)]
struct Report {
    errors: Vec<JsonValue>,
    warnings: Vec<JsonValue>,
    skipped: usize,
}

impl Bundle {
    fn documents(&self, report: &mut Report) -> Vec<Document<'_>> {
        let mut docs = Vec::new();
        for (path, text) in &self.files {
            match parse_document(path, text) {
                Ok(doc) if doc.reserved() || doc.kind().is_some() => docs.push(doc),
                Ok(_) => {
                    report.skipped += 1;
                    report.warnings.push(diagnostic(
                        path,
                        1,
                        "No nonempty type. Skipped this Markdown file.",
                    ));
                }
                Err(err) => {
                    report.skipped += 1;
                    report.errors.push(err);
                }
            }
        }
        docs
    }
}

pub(crate) fn search(
    root: &Path,
    query: &str,
    offset: usize,
    limit: usize,
) -> Result<JsonValue, String> {
    if query.trim().is_empty() {
        return Err("Search query must not be empty".into());
    }
    if !(1..=100).contains(&limit) {
        return Err("Search limit must be between 1 and 100".into());
    }
    let bundle = walk(root)?;
    let mut report = Report::default();
    let needle = query.to_lowercase();
    let mut matches = Vec::new();
    let mut total = 0usize;
    for doc in bundle
        .documents(&mut report)
        .iter()
        .filter(|d| !d.reserved())
    {
        for (i, line) in doc.text.lines().enumerate() {
            let lower = line.to_lowercase();
            let Some(pos) = lower.find(&needle) else {
                continue;
            };
            if total >= offset && matches.len() < limit {
                let start = lower[..pos].chars().count().saturating_sub(200);
                let text: String = line.chars().skip(start).take(1200).collect();
                matches.push(
                    json!({"path":doc.path,"line":i+1,"type":doc.kind(),"status":doc.status(),
                    "text":text,"truncated":start>0 || text.len()!=line.len()}),
                );
            }
            total += 1;
        }
    }
    Ok(
        json!({"query":query,"offset":offset,"limit":limit,"total":total,"skipped":report.skipped,
        "matches":matches,"errors":report.errors,"warnings":report.warnings}),
    )
}

pub(crate) fn validate(root: &Path) -> Result<JsonValue, String> {
    let bundle = walk(root)?;
    let mut report = Report::default();
    let docs = bundle.documents(&mut report);
    let version = docs
        .iter()
        .find(|d| d.path == "index.md")
        .and_then(|d| d.metadata.get("okf_version"))
        .and_then(YamlValue::as_str);
    checks::check(&docs, &bundle.paths, &mut report);
    let conforms = report.errors.is_empty();
    let project_language = root
        .parent()
        .filter(|p| p.ends_with(".agents/knowledge"))
        .and_then(|_| root.file_name())
        .and_then(|s| s.to_str());
    if project_language.is_some() {
        for (name, kind) in [
            ("glossary.md", "Subtitle Glossary"),
            ("characters.md", "Character Voices"),
            ("decisions.md", "Editorial Decisions"),
        ] {
            if !docs
                .iter()
                .any(|d| d.path == name && d.kind() == Some(kind))
            {
                report.errors.push(diagnostic(
                    name,
                    1,
                    format!("Expected Project Knowledge concept of type {kind}."),
                ));
            }
        }
    }
    glossary::check(
        &docs,
        project_language,
        &mut report.errors,
        &mut report.warnings,
    );
    Ok(
        json!({"valid":report.errors.is_empty(),"structure_valid":conforms,"okf_version":"0.3","bundle_version":version,
        "concept_count":docs.iter().filter(|d|!d.reserved()).count(),"skipped":report.skipped,
        "errors":report.errors,"warnings":report.warnings}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yaml_mapping_and_delimiters() {
        let doc = parse_document(
            "a.md",
            "---\r\ntype: Custom\r\nx-new: [one, two]\r\n---\r\nBody",
        )
        .unwrap();
        assert_eq!(doc.body_line, 5);
        assert_eq!(doc.kind(), Some("Custom"));
        for input in [
            "---\n- item\n---",
            "---\ntype: X\ntype: Y\n---",
            "---\ntype: X",
        ] {
            assert!(parse_document("a.md", input).is_err());
        }
    }
    #[test]
    fn search_paginates_lines_and_skips_nonconcepts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("arc")).unwrap();
        for name in ["arc/term.md", "arc/index.md", ".hidden.md"] {
            fs::write(
                root.join(name),
                "---\ntype: X\nstatus: draft\n---\nÁgua 水\nágua 水",
            )
            .unwrap();
        }
        fs::write(root.join("README.md"), "água").unwrap();
        let page = search(root, "ÁGUA", 1, 1).unwrap();
        assert_eq!(page["total"], 2);
        assert_eq!(page["skipped"], 1);
        assert_eq!(page["matches"][0]["line"], 6);
        assert_eq!(page["matches"][0]["status"], "draft");
        assert_eq!(search(root, "水", 0, 2).unwrap()["total"], 2);
        assert!(search(root, " ", 0, 2).is_err());
        assert!(search(root, "a", 0, 101).is_err());
        assert!(validate(Path::new("relative")).is_err());
    }
}

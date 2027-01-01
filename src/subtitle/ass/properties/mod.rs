mod update;
pub use update::{StyleChange, update_ass};
#[cfg(test)]
mod tests;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Range,
    path::Path,
};

#[derive(Clone, Debug)]
pub(crate) struct AssGlobal {
    pub lines: Vec<AssLine>,
    pub styles: Vec<AssStyle>,
    pub dependencies: Vec<StyleDependency>,
    pub missing_styles: Vec<String>,
    pub duplicate_styles: Vec<String>,
    pub malformed: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct AssLine {
    pub range: Range<usize>,
    pub section: Option<String>,
    pub key: Option<String>,
    pub value_range: Option<Range<usize>>,
    pub comment: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct AssStyle {
    pub name: String,
    pub name_range: Range<usize>,
    pub range: Range<usize>,
    pub fields: BTreeMap<String, String>,
    pub field_ranges: BTreeMap<String, Range<usize>>,
}

#[derive(Clone, Debug)]
pub(crate) struct StyleDependency {
    pub style: String,
    pub kind: DependencyKind,
    pub source_range: Range<usize>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DependencyKind {
    Dialogue,
    Comment,
    InlineReset,
}

#[derive(Serialize)]
pub struct AssInspection {
    path: String,
    revision: String,
    bom: bool,
    line_ending: String,
    script_info: Vec<InspectionKeyValue>,
    styles: Vec<InspectionStyle>,
    dependencies: Vec<InspectionDependency>,
    missing_styles: Vec<String>,
    duplicate_styles: Vec<String>,
    malformed: Vec<String>,
}

#[derive(Serialize)]
struct InspectionKeyValue {
    key: String,
    value: String,
    line: usize,
}
#[derive(Serialize)]
struct InspectionStyle {
    name: String,
    fields: BTreeMap<String, String>,
    line: usize,
}
#[derive(Serialize)]
struct InspectionDependency {
    style: String,
    dialogue_count: usize,
    comment_count: usize,
    inline_reset_count: usize,
}

fn eq(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b)
}

pub(crate) fn parse(content: &str) -> AssGlobal {
    let mut lines = Vec::new();
    let mut styles = Vec::new();
    let mut dependencies = Vec::new();
    let mut malformed = Vec::new();
    let mut section: Option<String> = None;
    let mut style_format: Vec<(String, Range<usize>)> = Vec::new();
    let mut event_format: Vec<(String, Range<usize>)> = Vec::new();
    let mut offset = 0usize;

    for full in content.split_inclusive('\n') {
        let no_eol_len = full.trim_end_matches(['\r', '\n']).len();
        let line_range = offset..offset + full.len();
        let content_range = offset..offset + no_eol_len;
        let raw = &content[..content_range.end];
        let mut start = content_range.start;
        if raw[start..].starts_with('\u{feff}') {
            start += '\u{feff}'.len_utf8();
        }
        let line = &content[start..content_range.end];
        let trimmed = line.trim();

        let mut key = None;
        let mut value_range = None;
        let mut comment = false;

        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = Some(trimmed[1..trimmed.len() - 1].trim().to_owned());
            style_format.clear();
            event_format.clear();
        } else if trimmed.starts_with(';') {
            comment = true;
        } else if let Some((k, v)) = line.split_once(':') {
            let data_start = start + k.len() + 1;
            let value_start = data_start + v.len() - v.trim_start().len();
            let value_end = value_start + v.trim().len();

            key = Some(k.trim().to_owned());
            value_range = Some(value_start..value_end);
            if section.as_deref().is_some_and(|s| eq(s, "V4+ Styles")) {
                if eq(k, "Format") {
                    style_format = split_columns(v, data_start);
                    if invalid_format(&style_format, true) {
                        malformed.push(format!(
                            "Invalid V4+ Styles Format at byte {}",
                            line_range.start
                        ));
                    }
                } else if eq(k, "Style") {
                    if let Some((fields, ranges)) = fields_from_format(v, data_start, &style_format)
                    {
                        if let Some((idx, _)) = style_format
                            .iter()
                            .enumerate()
                            .find(|(_, (n, _))| eq(n, "Name"))
                        {
                            if let Some(name) = fields.get("name").filter(|n| !n.is_empty()) {
                                let name_range = ranges[idx].clone();
                                let field_ranges = style_format
                                    .iter()
                                    .zip(ranges.iter())
                                    .map(|((n, _), r)| (n.to_lowercase(), r.clone()))
                                    .collect();
                                styles.push(AssStyle {
                                    name: name.clone(),
                                    name_range,
                                    range: line_range.clone(),
                                    fields,
                                    field_ranges,
                                });
                            } else {
                                malformed.push(format!(
                                    "Style record has an empty Name at byte {}",
                                    line_range.start
                                ));
                            }
                        }
                    } else {
                        malformed.push(format!(
                            "Malformed Style record at byte {}",
                            line_range.start
                        ));
                    }
                }
            } else if section.as_deref().is_some_and(|s| eq(s, "Events")) {
                if eq(k, "Format") {
                    event_format = split_columns(v, data_start);
                    if invalid_format(&event_format, false) {
                        malformed.push(format!(
                            "Invalid Events Format at byte {}",
                            line_range.start
                        ));
                    }
                } else if eq(k, "Dialogue") || eq(k, "Comment") {
                    let vals = split_event_fields(v, event_format.len());
                    if !event_format.is_empty() && vals.len() == event_format.len() {
                        for (index, (name, _)) in event_format.iter().enumerate() {
                            if eq(name, "Style") {
                                let (raw, range) = &vals[index];
                                let style = raw.trim_start_matches([' ', '\t', '*']);
                                let offset = raw.len() - style.len();
                                if !style.trim().is_empty() {
                                    let trimmed_start = offset;
                                    let trimmed_end = offset + style.trim_end().len();
                                    dependencies.push(StyleDependency {
                                        style: style.trim().to_owned(),
                                        kind: if eq(k, "Dialogue") {
                                            DependencyKind::Dialogue
                                        } else {
                                            DependencyKind::Comment
                                        },
                                        source_range: data_start + range.start + trimmed_start
                                            ..data_start + range.start + trimmed_end,
                                    });
                                }
                            }
                            if eq(name, "Text") {
                                collect_resets(
                                    &vals[index].0,
                                    data_start + vals[index].1.start,
                                    &mut dependencies,
                                );
                            }
                        }
                    } else {
                        malformed.push(format!(
                            "Malformed {} record at byte {}",
                            k.trim(),
                            line_range.start
                        ));
                    }
                }
            }
        }
        lines.push(AssLine {
            range: line_range,
            section: section.clone(),
            key,
            value_range,
            comment,
        });
        offset += full.len();
    }
    // split_inclusive omits no bytes, but an empty file has no lines.
    let mut declared = BTreeSet::new();
    let mut duplicate_styles = Vec::new();
    for style in &styles {
        if !declared.insert(style.name.to_lowercase()) {
            duplicate_styles.push(style.name.clone());
        }
    }
    let mut missing_styles = Vec::new();
    let mut seen_missing = BTreeSet::new();
    for dep in &dependencies {
        if !declared.contains(&dep.style.to_lowercase())
            && seen_missing.insert(dep.style.to_lowercase())
        {
            missing_styles.push(dep.style.clone());
        }
    }
    AssGlobal {
        lines,
        styles,
        dependencies,
        missing_styles,
        duplicate_styles,
        malformed,
    }
}

fn split_columns(value: &str, absolute_start: usize) -> Vec<(String, Range<usize>)> {
    let mut out = Vec::new();
    let mut at = 0;
    for part in value.split(',') {
        let left = part.len() - part.trim_start().len();
        let right = left + part.trim().len();
        out.push((
            part.trim().to_owned(),
            absolute_start + at + left..absolute_start + at + right,
        ));
        at += part.len() + 1;
    }
    out
}

fn invalid_format(format: &[(String, Range<usize>)], styles: bool) -> bool {
    let mut seen = BTreeSet::new();
    format.is_empty()
        || format
            .iter()
            .any(|(name, _)| name.is_empty() || !seen.insert(name.to_lowercase()))
        || if styles {
            !format.iter().any(|(name, _)| eq(name, "Name"))
        } else {
            !format.iter().any(|(name, _)| eq(name, "Style"))
                || !format.last().is_some_and(|(n, _)| eq(n, "Text"))
        }
}

type ParsedFields = (BTreeMap<String, String>, Vec<Range<usize>>);
fn fields_from_format(
    value: &str,
    absolute_start: usize,
    format: &[(String, Range<usize>)],
) -> Option<ParsedFields> {
    let vals = split_columns(value, absolute_start);
    if vals.len() != format.len() {
        return None;
    }
    let mut fields = BTreeMap::new();
    let mut ranges = Vec::new();
    for ((name, _), (val, range)) in format.iter().zip(vals) {
        fields.insert(name.to_lowercase(), val);
        ranges.push(range);
    }
    Some((fields, ranges))
}

fn split_event_fields(value: &str, count: usize) -> Vec<(String, Range<usize>)> {
    if count == 0 {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut start = 0;
    for _ in 0..count.saturating_sub(1) {
        let Some(rel) = value[start..].find(',') else {
            return Vec::new();
        };
        let end = start + rel;
        result.push((value[start..end].to_owned(), start..end));
        start = end + 1;
    }
    result.push((value[start..].to_owned(), start..value.len()));
    result
}

fn collect_resets(text: &str, abs_start: usize, out: &mut Vec<StyleDependency>) {
    let mut rest = text;
    let mut base = 0;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let block = &after[..close];
        let mut pos = 0;
        while let Some(found) = block[pos..].find("\\r") {
            let at = pos + found;
            let value_start = at + 2;
            let end = block[value_start..]
                .find('\\')
                .map(|n| value_start + n)
                .unwrap_or(block.len());
            let value = block[value_start..end].trim();
            if !value.is_empty() {
                let left =
                    block[value_start..end].len() - block[value_start..end].trim_start().len();
                out.push(StyleDependency {
                    style: value.to_owned(),
                    kind: DependencyKind::InlineReset,
                    source_range: abs_start + base + open + 1 + value_start + left
                        ..abs_start + base + open + 1 + value_start + left + value.len(),
                });
            }
            pos = (end.max(at + 2)).min(block.len());
            if pos >= block.len() {
                break;
            }
        }
        let consumed = open + close + 2;
        base += consumed;
        rest = &rest[consumed..];
    }
}

fn check_endings(content: &str) -> crate::subtitle::Result<()> {
    if content
        .split_inclusive('\n')
        .any(|line| line.trim_end_matches("\r\n").contains('\r'))
    {
        return Err(crate::subtitle::error("Use LF or CRLF line endings"));
    }
    Ok(())
}

pub fn inspect_ass(path: &str) -> crate::subtitle::Result<AssInspection> {
    if !Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ass"))
    {
        return Err(crate::subtitle::error("Expected an .ass file"));
    }
    let bytes =
        fs::read(path).map_err(|e| crate::subtitle::error(format!("Cannot read {path}: {e}")))?;
    let revision = super::hash(&bytes);
    let content = String::from_utf8(bytes)
        .map_err(|_| crate::subtitle::error("File is not UTF-8; inspection unsupported"))?;
    check_endings(&content)?;
    let global = parse(&content);
    let bom = content.starts_with('\u{feff}');
    let line_ending = if content.contains("\r\n") {
        "crlf"
    } else if content.contains('\n') {
        "lf"
    } else if content.contains('\r') {
        "cr"
    } else {
        "none"
    }
    .to_owned();
    let mut script_info = Vec::new();
    for line in &global.lines {
        if line
            .section
            .as_deref()
            .is_some_and(|s| eq(s, "Script Info"))
            && !line.comment
            && let (Some(key), Some(value_range)) = (&line.key, &line.value_range)
        {
            script_info.push(InspectionKeyValue {
                key: key.clone(),
                value: content[value_range.clone()].trim().to_owned(),
                line: line_number(&content, line.range.start),
            });
        }
    }
    let styles = global
        .styles
        .iter()
        .map(|s| InspectionStyle {
            name: s.name.clone(),
            fields: s.fields.clone(),
            line: line_number(&content, s.range.start),
        })
        .collect();
    let mut counts: BTreeMap<String, (String, usize, usize, usize)> = BTreeMap::new();
    for dependency in &global.dependencies {
        let key = dependency.style.to_lowercase();
        let entry = counts
            .entry(key)
            .or_insert((dependency.style.clone(), 0, 0, 0));
        match dependency.kind {
            DependencyKind::Dialogue => entry.1 += 1,
            DependencyKind::Comment => entry.2 += 1,
            DependencyKind::InlineReset => entry.3 += 1,
        }
    }
    let dependencies = counts
        .into_values()
        .map(
            |(style, dialogue_count, comment_count, inline_reset_count)| InspectionDependency {
                style,
                dialogue_count,
                comment_count,
                inline_reset_count,
            },
        )
        .collect();
    Ok(AssInspection {
        path: Path::new(path).display().to_string(),
        revision,
        bom,
        line_ending,
        script_info,
        styles,
        dependencies,
        missing_styles: global.missing_styles,
        duplicate_styles: global.duplicate_styles,
        malformed: global.malformed,
    })
}
fn line_number(content: &str, offset: usize) -> usize {
    content.as_bytes()[..offset]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

#[cfg(test)]
mod parser_tests {
    use super::*;

    #[test]
    fn parses_dynamic_styles_and_style_dependencies_with_original_ranges() {
        let text = "\u{feff}[Script Info]\r\nTitle: Demo\r\n[V4+ Styles]\r\nFormat: Fontsize, Name, Fontname\r\nStyle: 20, Main, Arial\r\n[Events]\r\nFormat: Style, Text\r\nDialogue: Main, {\\rMain}Hi there\r\nComment: Ghost, x\r\nDialogue: Main, {\\r\\bord2}Bare\r\n";
        let parsed = parse(text);
        assert_eq!(parsed.styles.len(), 1);
        let style = &parsed.styles[0];
        assert_eq!(style.name, "Main");
        assert_eq!(&text[style.name_range.clone()], "Main");
        assert_eq!(&text[style.field_ranges["name"].clone()], "Main");
        assert!(text[style.range.clone()].ends_with("\r\n"));
        assert_eq!(
            parsed
                .dependencies
                .iter()
                .filter(|d| matches!(d.kind, DependencyKind::Dialogue))
                .count(),
            2
        );
        assert_eq!(
            parsed
                .dependencies
                .iter()
                .filter(|d| matches!(d.kind, DependencyKind::Comment))
                .count(),
            1
        );
        assert_eq!(
            parsed
                .dependencies
                .iter()
                .filter(|d| matches!(d.kind, DependencyKind::InlineReset))
                .count(),
            1
        );
        assert_eq!(parsed.missing_styles, vec!["Ghost"]);
        assert_eq!(
            &text[parsed
                .dependencies
                .iter()
                .find(|d| matches!(d.kind, DependencyKind::InlineReset))
                .unwrap()
                .source_range
                .clone()],
            "Main"
        );
    }
}

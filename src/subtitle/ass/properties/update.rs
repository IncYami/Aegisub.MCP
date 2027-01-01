use crate::subtitle::ass::properties::{AssGlobal, AssStyle, parse};
use crate::subtitle::{
    Document, Result,
    ass::hash,
    ass::mutation::destination,
    autosave::{lock_for_edit, write_with_autosave},
    edit::EDIT_LOCK,
    error,
};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
};

type Fields = BTreeMap<String, String>;
type Properties = BTreeMap<String, Option<String>>;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum StyleChange {
    Create {
        name: String,
        /// Copy this style. The default is Default.
        based_on: Option<String>,
        #[serde(default)]
        fields: Fields,
    },
    Update {
        name: String,
        fields: Fields,
    },
    Rename {
        name: String,
        new_name: String,
    },
    Delete {
        name: String,
    },
}

#[derive(Serialize)]
pub struct AssGlobalUpdate {
    previous_revision: String,
    revision: String,
    autosave_path: String,
    properties: Vec<String>,
    style_actions: usize,
    references_updated: usize,
}

fn clean(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && !s.chars().any(char::is_control)
}

fn positive_int(s: &str) -> bool {
    s.parse::<i32>().is_ok_and(|n| n > 0)
}

fn valid_property(key: &str, value: &str) -> bool {
    clean(value)
        && match key {
            "scripttype" => value.eq_ignore_ascii_case("v4.00+"),
            "playresx" | "playresy" | "layoutresx" | "layoutresy" => positive_int(value),
            "wrapstyle" => matches!(value, "0" | "1" | "2" | "3"),
            "scaledborderandshadow" | "kerning" => {
                matches!(value.to_ascii_lowercase().as_str(), "yes" | "no")
            }
            "ycbcr matrix" => matches!(
                value,
                "None"
                    | "TV.601"
                    | "PC.601"
                    | "TV.709"
                    | "PC.709"
                    | "TV.240M"
                    | "PC.240M"
                    | "TV.FCC"
                    | "PC.FCC"
            ),
            "timer" => value.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.),
            _ => true,
        }
}

fn valid_field(key: &str, value: &str) -> bool {
    if !clean(value) || value.contains(',') {
        return false;
    }
    let number = value.parse::<f64>().ok().filter(|n| n.is_finite());
    match key {
        "fontname" => true,
        "fontsize" | "scalex" | "scaley" => number.is_some_and(|n| n > 0.),
        "outline" | "shadow" => number.is_some_and(|n| n >= 0.),
        "spacing" | "angle" => number.is_some(),
        "marginl" | "marginr" | "marginv" => value.parse::<i32>().is_ok_and(|n| n >= 0),
        "encoding" => value.parse::<u8>().is_ok(),
        "alignment" => matches!(value.parse::<u8>(), Ok(1..=9)),
        "borderstyle" => matches!(value, "1" | "3" | "4"),
        "bold" | "italic" | "underline" | "strikeout" => matches!(value, "0" | "-1" | "1"),
        "primarycolour" | "secondarycolour" | "outlinecolour" | "backcolour" => {
            value
                .strip_prefix("&H")
                .or_else(|| value.strip_prefix("&h"))
                .is_some_and(|hex| {
                    matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
                })
                || value.parse::<i32>().is_ok()
                || value.parse::<u32>().is_ok()
        }
        _ => false,
    }
}

fn check_name(data: &AssGlobal, name: &str) -> Result<()> {
    if !clean(name)
        || name.contains([',', '{', '}', '\\', '(', ')'])
        || name.starts_with('*')
        || data
            .styles
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(name))
    {
        return Err(error(format!("Invalid or duplicate style name: {name}")));
    }
    Ok(())
}

fn find_style<'a>(data: &'a AssGlobal, name: &str) -> Result<&'a AssStyle> {
    data.styles
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| error(format!("Unknown ASS style: {name}")))
}

fn apply(text: &mut String, mut edits: Vec<(Range<usize>, String)>) -> Result<()> {
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let mut limit = text.len();
    for (r, value) in edits.into_iter().rev() {
        if r.end > limit || text.get(r.clone()).is_none() {
            return Err(error("Invalid or overlapping ASS fields"));
        }
        limit = r.start;
        text.replace_range(r, &value);
    }
    Ok(())
}

fn eol(text: &str) -> &'static str {
    if text
        .split_once('\n')
        .is_some_and(|(line, _)| line.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}

fn properties(text: &mut String, data: &AssGlobal, changes: &Properties) -> Result<()> {
    let mut edits = Vec::new();
    let mut seen = HashSet::new();
    let mut added = Vec::new();
    for (key, value) in changes {
        let lower = key.to_ascii_lowercase();
        if !clean(key)
            || key.contains([':', '[', ']'])
            || key.starts_with([';', '!'])
            || !seen.insert(lower.clone())
        {
            return Err(error(format!("Invalid or repeated property: {key}")));
        }
        let mut entries = data.lines.iter().filter(|l| {
            !l.comment
                && l.section
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("Script Info"))
                && l.key
                    .as_deref()
                    .is_some_and(|k| k.eq_ignore_ascii_case(key))
        });
        let entry = entries.next();
        if entries.next().is_some() {
            return Err(error(format!("Ambiguous property: {key}")));
        }
        match value {
            Some(v) if valid_property(&lower, v) => {
                if let Some(range) = entry.and_then(|l| l.value_range.clone()) {
                    edits.push((range, v.clone()));
                } else {
                    added.push(format!("{key}: {v}"));
                }
            }
            None if !matches!(lower.as_str(), "scripttype" | "playresx" | "playresy") => {
                let line = entry.ok_or_else(|| error(format!("Unknown property: {key}")))?;
                edits.push((line.range.clone(), String::new()));
            }
            _ => return Err(error(format!("Invalid value or removal for {key}"))),
        }
    }
    if !added.is_empty() {
        let header = data
            .lines
            .iter()
            .find(|l| {
                text[l.range.clone()]
                    .trim_start_matches('\u{feff}')
                    .trim()
                    .eq_ignore_ascii_case("[Script Info]")
            })
            .ok_or_else(|| error("Missing Script Info"))?;
        let at = header.range.end;
        let nl = eol(text);
        let insertion = if text[..at].ends_with('\n') {
            format!("{}{nl}", added.join(nl))
        } else {
            format!("{nl}{}", added.join(nl))
        };
        edits.push((at..at, insertion));
    }
    apply(text, edits)
}

fn style_record(
    text: &str,
    style: &AssStyle,
    fields: &Fields,
    name: Option<&str>,
) -> Result<String> {
    let mut record = text[style.range.clone()].to_owned();
    let local = |r: &Range<usize>| r.start - style.range.start..r.end - style.range.start;
    let mut edits = Vec::new();
    let mut seen = HashSet::new();
    if let Some(name) = name {
        edits.push((local(&style.name_range), name.to_owned()));
    }
    for (key, value) in fields {
        let lower = key.to_ascii_lowercase();
        let range = style
            .field_ranges
            .get(&lower)
            .ok_or_else(|| error(format!("Unknown style field: {key}")))?;
        if !seen.insert(lower.clone()) || !valid_field(&lower, value) {
            return Err(error(format!("Invalid or repeated field: {key}")));
        }
        edits.push((local(range), value.clone()));
    }
    apply(&mut record, edits)?;
    Ok(record)
}

fn change_style(text: &mut String, data: &AssGlobal, action: &StyleChange) -> Result<usize> {
    match action {
        StyleChange::Create {
            name,
            based_on,
            fields,
        } => {
            check_name(data, name)?;
            let base = find_style(data, based_on.as_deref().unwrap_or("Default"))?;
            let mut record = style_record(text, base, fields, Some(name))?;
            if !record.ends_with('\n') {
                record.insert_str(0, eol(text));
            }
            text.insert_str(base.range.end, &record);
        }
        StyleChange::Update { name, fields } => {
            if fields.is_empty() {
                return Err(error("Supply at least one style field"));
            }
            let style = find_style(data, name)?;
            let record = style_record(text, style, fields, None)?;
            text.replace_range(style.range.clone(), &record);
        }
        StyleChange::Rename { name, .. } | StyleChange::Delete { name } => {
            let style = find_style(data, name)?;
            if name.eq_ignore_ascii_case("Default") {
                return Err(error("Keep the Default style"));
            }
            let mut refs = data
                .dependencies
                .iter()
                .filter(|d| d.style.eq_ignore_ascii_case(name));
            if let StyleChange::Rename { new_name, .. } = action {
                check_name(data, new_name)?;
                let mut edits = vec![(style.name_range.clone(), new_name.clone())];
                for dep in refs {
                    if !text
                        .get(dep.source_range.clone())
                        .is_some_and(|v| v.eq_ignore_ascii_case(name))
                    {
                        return Err(error("Cannot locate the exact style reference"));
                    }
                    edits.push((dep.source_range.clone(), new_name.clone()));
                }
                let count = edits.len() - 1;
                apply(text, edits)?;
                return Ok(count);
            }
            if refs.next().is_some() {
                return Err(error(format!("Style is still in use: {name}")));
            }
            text.replace_range(style.range.clone(), "");
        }
    }
    Ok(0)
}

fn checked(text: &str) -> Result<AssGlobal> {
    let data = parse(text);
    if let Some(problem) = data.malformed.first() {
        return Err(error(problem.clone()));
    }
    if let Some(name) = data.duplicate_styles.first() {
        return Err(error(format!("Duplicate style: {name}")));
    }
    for header in ["[Script Info]", "[V4+ Styles]"] {
        if text
            .lines()
            .filter(|line| {
                line.trim_start_matches('\u{feff}')
                    .trim()
                    .eq_ignore_ascii_case(header)
            })
            .count()
            != 1
        {
            return Err(error(format!("Expected one {header} section")));
        }
    }
    Ok(data)
}

pub fn update_ass(
    path: &str,
    expected_revision: &str,
    script_info: &Properties,
    styles: &[StyleChange],
) -> Result<AssGlobalUpdate> {
    let path = destination(path)?;
    let _guard = EDIT_LOCK
        .lock()
        .map_err(|_| error("Edit lock is unavailable"))?;
    // Validate the batch before creating the lock file.
    let doc = Document::open(&path)?;
    if doc.revision != expected_revision {
        return Err(error("Revision conflict: inspect the subtitle again"));
    }
    let mut output = doc.content;
    super::check_endings(&output)?;
    let mut data = checked(&output)?;
    if !script_info.is_empty() {
        properties(&mut output, &data, script_info)?;
        data = checked(&output)?;
    }
    let mut references_updated = 0;
    for action in styles {
        references_updated += change_style(&mut output, &data, action)?;
        data = checked(&output)?;
    }
    let revision = hash(output.as_bytes());
    if revision == doc.revision {
        return Err(error("No ASS changes to save"));
    }
    let _file_lock = lock_for_edit(&path)?;
    let autosave_path = write_with_autosave(&path, &doc.revision, &output)?;
    Ok(AssGlobalUpdate {
        previous_revision: doc.revision,
        revision,
        autosave_path: autosave_path.display().to_string(),
        properties: script_info.keys().cloned().collect(),
        style_actions: styles.len(),
        references_updated,
    })
}

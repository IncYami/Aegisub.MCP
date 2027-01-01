mod collect;
mod variants;
use crate::subtitle::{Result, error};
pub use collect::collect_fonts;
use serde::Serialize;
#[cfg(not(windows))]
use std::process::Command;
use std::{collections::BTreeSet, path::PathBuf};
pub(crate) use variants::{FontVariant, eligible_variants, validate_candidates};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::installed_fonts;
#[derive(Clone)]
struct FontFace {
    names: Vec<String>,
    family: String,
    output_name: String,
    weight: u32,
    italic: bool,
    charset: String,
    path: PathBuf,
}

fn normalized_name(name: &str) -> String {
    name.trim().trim_start_matches('@').to_lowercase()
}

#[cfg(not(windows))]
fn installed_fonts(_requests: &[FontRequest]) -> Result<Vec<FontFace>> {
    let output = Command::new("fc-list")
        .args([
            "-f",
            "%{family}\t%{style}\t%{fullname}\t%{weight}\t%{slant}\t%{charset}\t%{file}\n",
        ])
        .output()
        .map_err(|e| error(format!("Cannot run fontconfig fc-list: {e}")))?;
    if !output.status.success() {
        return Err(error(format!(
            "fontconfig fc-list failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let listing = String::from_utf8(output.stdout)
        .map_err(|_| error("fontconfig returned non-UTF-8 output"))?;
    let mut faces = Vec::new();
    for line in listing.lines() {
        let fields = line.splitn(7, '\t').collect::<Vec<_>>();
        if fields.len() != 7 {
            continue;
        }
        let path = PathBuf::from(fields[6]);
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "ttf" | "otf" | "ttc" | "otc") {
            continue;
        }
        let names = fields[0]
            .split(',')
            .chain(fields[2].split(','))
            .map(normalized_name)
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        if names.is_empty() {
            continue;
        }
        let family = fields[0].split(',').next().unwrap_or_default().trim();
        let style = fields[1].split(',').next().unwrap_or_default().trim();
        faces.push(FontFace {
            names,
            family: family.to_owned(),
            output_name: standardized_font_name(family, style),
            weight: fields[3].parse().unwrap_or(80),
            italic: fields[4].parse::<u32>().is_ok_and(|slant| slant >= 100),
            charset: fields[5].to_owned(),
            path,
        });
    }
    Ok(faces)
}

fn filename_component(value: &str) -> String {
    let mut result = String::new();
    let mut separator = false;
    for character in value.chars() {
        if character.is_alphanumeric() {
            if separator && !result.is_empty() {
                result.push('-');
            }
            result.push(character);
            separator = false;
        } else {
            separator = true;
        }
    }
    result
}

fn standardized_font_name(family: &str, style: &str) -> String {
    let family = filename_component(family);
    let style = filename_component(style);
    match (family.is_empty(), style.is_empty()) {
        (false, false) => format!("{family}-{style}"),
        (false, true) => family,
        (true, false) => style,
        (true, true) => "font".to_owned(),
    }
}

#[derive(Clone)]
struct FontRequest {
    font: String,
    bold: bool,
    italic: bool,
    chars: BTreeSet<char>,
}

#[derive(Serialize)]
pub struct CollectedFontFile {
    source_path: String,
    destination_path: String,
    already_present: bool,
}

#[derive(Serialize)]
pub struct FontCollectionResult {
    subtitle_path: String,
    destination_path: String,
    required_fonts: Vec<String>,
    files: Vec<CollectedFontFile>,
    warnings: Vec<FontWarning>,
    dry_run: bool,
    would_copy: Vec<String>,
}

#[derive(Serialize)]
pub struct FontWarning {
    kind: &'static str,
    font_name: String,
    message: String,
}

use super::*;
use std::{fs, path::Path};
pub(crate) fn validate_candidates(
    candidates: &[String],
) -> std::result::Result<BTreeSet<String>, String> {
    if !(1..=8).contains(&candidates.len()) {
        return Err("Supply 1 to 8 approved font families".into());
    }
    let mut wanted = BTreeSet::new();
    for family in candidates {
        if family.trim() != family
            || family.is_empty()
            || family.len() > 128
            || family.starts_with('@')
            || family.contains(['\\', '{', '}', ','])
            || family.chars().any(char::is_control)
            || !wanted.insert(normalized_name(family))
        {
            return Err("Use distinct, plain family names in font_candidates".into());
        }
    }
    Ok(wanted)
}

/// An upright face with a verified family name and glyph coverage.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct FontVariant {
    pub family: String,
    pub ass_name: String,
    pub weight: u16,
    pub bold: bool,
    pub postscript_name: String,
}

impl FontVariant {
    pub fn tags(&self) -> String {
        // A request for 400 can trigger synthetic bold on ultra-light faces.
        let value = if self.weight < 250 {
            self.weight
        } else {
            u16::from(self.bold)
        };
        format!(r"\fn{}\b{value}", self.ass_name)
    }
}

fn face_variants(
    data: &[u8],
    candidates: &[String],
    chars: &BTreeSet<char>,
    result: &mut Vec<FontVariant>,
) {
    use ttf_parser::{Face, fonts_in_collection, name_id};
    for index in 0..fonts_in_collection(data).unwrap_or(1).min(256) {
        let Ok(face) = Face::parse(data, index) else {
            continue;
        };
        if face.is_italic() || face.is_oblique() {
            continue;
        }
        let mut families = BTreeSet::new();
        let mut legacy = None;
        let mut ps = None;
        for name in face.names() {
            if !matches!(
                name.name_id,
                name_id::FAMILY | name_id::TYPOGRAPHIC_FAMILY | name_id::POST_SCRIPT_NAME
            ) {
                continue;
            }
            let Some(value) = name.to_string() else {
                continue;
            };
            if name.name_id == name_id::POST_SCRIPT_NAME {
                ps = Some(value);
            } else {
                families.insert(normalized_name(&value));
                if name.name_id == name_id::FAMILY
                    && (legacy.is_none() || name.language_id == 0x409)
                {
                    legacy = Some(value);
                }
            }
        }
        let Some(family) = candidates
            .iter()
            .find(|s| families.contains(&normalized_name(s)))
        else {
            continue;
        };
        let (Some(ass_name), Some(postscript_name)) = (legacy, ps) else {
            continue;
        };
        if validate_candidates(std::slice::from_ref(&ass_name)).is_err()
            || postscript_name.is_empty()
            || postscript_name.contains([',', '\r', '\n'])
            || !chars
                .iter()
                .all(|&ch| face.glyph_index(ch).is_some_and(|g| g.0 != 0))
        {
            continue;
        }
        let weight = face.weight().to_number();
        // A named ExtraBold face can be Regular in its own legacy family.
        result.push(FontVariant {
            family: family.clone(),
            ass_name,
            weight,
            bold: face.is_bold() || weight == 700,
            postscript_name,
        });
    }
}

/// Read the same OpenType metadata for staged files and installed fonts.
pub(crate) fn eligible_variants(
    candidates: &[String],
    fonts_dir: Option<&Path>,
    text: &str,
) -> std::result::Result<Vec<FontVariant>, String> {
    let wanted = validate_candidates(candidates)?;
    let chars: BTreeSet<_> = text
        .replace(r"\h", " ")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut variants = Vec::new();
    if let Some(dir) = fonts_dir {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            face_variants(&bytes, candidates, &chars, &mut variants);
        }
    }
    let requests: Vec<_> = candidates
        .iter()
        .map(|name| FontRequest {
            font: name.clone(),
            bold: false,
            italic: false,
            chars: BTreeSet::new(),
        })
        .collect();
    #[cfg(windows)]
    let faces = windows::variant_fonts(&requests);
    #[cfg(not(windows))]
    let faces = installed_fonts(&requests);
    let faces = match faces {
        Ok(list) => list,
        Err(_) if !variants.is_empty() => Vec::new(),
        Err(err) => return Err(err.to_string()),
    };
    let paths = faces
        .into_iter()
        .filter(|f| !f.italic && f.names.iter().any(|name| wanted.contains(name)))
        .map(|f| f.path)
        .collect::<BTreeSet<_>>();
    for path in paths {
        if let Ok(bytes) = fs::read(path) {
            face_variants(&bytes, candidates, &chars, &mut variants);
        }
    }
    variants.sort_by_key(|v| {
        (
            candidates.iter().position(|name| name == &v.family),
            v.weight.abs_diff(400),
            v.weight,
            v.postscript_name.clone(),
        )
    });
    variants.dedup();
    if variants.is_empty() {
        return Err(
            "No approved upright font face covers the sign. Check font_candidates and fonts_dir"
                .into(),
        );
    }
    Ok(variants)
}

#[cfg(test)]
mod candidate_tests {
    use super::*;

    #[test]
    fn explicit_variant_tags_override_inherited_bold() {
        for (name, weight, bold, expected) in [
            ("Face", 400, false, r"\fnFace\b0"),
            ("Face Medium", 500, false, r"\fnFace Medium\b0"),
            ("Face SemiBold", 600, false, r"\fnFace SemiBold\b0"),
            ("Face", 700, true, r"\fnFace\b1"),
            ("Face ExtraBold", 800, false, r"\fnFace ExtraBold\b0"),
            ("Face Thin", 100, false, r"\fnFace Thin\b100"),
        ] {
            let variant = FontVariant {
                family: "Face".into(),
                ass_name: name.into(),
                weight,
                bold,
                postscript_name: "Face-Test".into(),
            };
            assert_eq!(variant.tags(), expected);
        }
    }
    #[test]
    fn rejects_unsafe_and_duplicate_font_candidates() {
        for invalid in ["", " Tinos", "@Test", "A,B", "A\\b1", "{A}", "A\nB", "A\0B"] {
            assert!(validate_candidates(&[invalid.into()]).is_err());
        }
        assert!(validate_candidates(&[]).is_err());
        assert!(validate_candidates(&["Lato".into(), "lato".into()]).is_err());
        assert!(validate_candidates(&vec![String::from("X"); 9]).is_err());
        assert!(validate_candidates(&["M PLUS Rounded 1c".into(), "Noto Sans JP".into()]).is_ok());
    }

    #[test]
    fn local_filenames_do_not_authorize_a_family() {
        let mut valid = Vec::new();
        face_variants(
            b"Lato",
            &["lato".into()],
            &BTreeSet::from(['A']),
            &mut valid,
        );
        assert!(valid.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn installed_families_require_approval_and_coverage() {
        let allowed = ["Segoe UI".into(), "P12 missing font".into(), "Arial".into()];
        assert_eq!(
            eligible_variants(&allowed, None, "AÇÃO")
                .unwrap()
                .into_iter()
                .filter(|v| v.weight == 400 && v.family == v.ass_name)
                .map(|v| v.family)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>(),
            ["Arial", "Segoe UI"]
        );
        assert!(eligible_variants(&allowed[1..2], None, "A").is_err());
        assert!(eligible_variants(&allowed, None, "\u{10ffff}").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn checks_local_family_and_full_glyph_coverage() {
        let data =
            fs::read(Path::new(&std::env::var_os("WINDIR").unwrap()).join("Fonts/arial.ttf"))
                .unwrap();
        let wanted = ["arial".into(), "arial extra".into()];
        let mut valid = Vec::new();
        face_variants(
            &data,
            &wanted,
            &BTreeSet::from(['Á', 'Ç', '\u{10ffff}']),
            &mut valid,
        );
        assert!(valid.is_empty());
        face_variants(&data, &wanted, &BTreeSet::from(['Á', 'Ç']), &mut valid);
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].family, "arial");
        assert_eq!(valid[0].weight, 400);
    }
}

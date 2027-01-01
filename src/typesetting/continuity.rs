use super::*;
use crate::video::frames;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Reference {
    pub position: (u32, u32),
    pub font_size: u32,
    pub spacing: Option<i32>,
    pub family: Option<String>,
    pub bold: Option<bool>,
}

pub(super) fn read(
    doc: &Document,
    args: &TypesettingArgs,
    member_id: usize,
    reference_id: usize,
) -> Result<Reference> {
    if member_id == 0
        || reference_id == 0
        || member_id > doc.events.len()
        || reference_id > doc.events.len()
    {
        return Err(error("Continuity event IDs must identify existing events"));
    }
    if member_id == reference_id {
        return Err(error("A continuity reference must use a different event"));
    }
    let member = &doc.events[member_id - 1];
    let source = &doc.events[reference_id - 1];
    if !collision::is_sign(&member.style, &args.sign_styles)
        || !collision::is_sign(&source.style, &args.sign_styles)
    {
        return Err(error("Continuity references require SIGN style events"));
    }

    let member_start = frames::ms(&member.start)?;
    let member_end = frames::ms(&member.end)?;
    let source_start = frames::ms(&source.start)?;
    let source_end = frames::ms(&source.end)?;
    if member_start >= member_end || source_start >= source_end {
        return Err(error(
            "Continuity events must have valid positive durations",
        ));
    }
    if member_start < source_end && source_start < member_end {
        return Err(error("Continuity events must not overlap in time"));
    }

    let raw = source.raw_text.as_str();
    let (block, text) = raw
        .strip_prefix('{')
        .and_then(|rest| rest.split_once('}'))
        .ok_or_else(|| error("The reference must contain one static positioned sign"))?;
    if text.trim().is_empty()
        || text.contains(['{', '}', '\\', '\n', '\r'])
        || text.chars().any(char::is_control)
        || raw.matches('{').count() != 1
        || raw.matches('}').count() != 1
    {
        return Err(error(
            "The reference text must be plain text without conflicting tags",
        ));
    }

    // Parse only static tags emitted by the sign fitter. Never replay raw ASS.
    static TAGS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"^\\an5\\pos\(([0-9]+),([0-9]+)\)\\q2\\fs([0-9]+)",
            r"(?:\\fsp(-?[0-9]+))?",
            r"(?:\\(?:bord[0-9.]+|shad[0-9.]+|blur[0-9.]+|[13][ca]&H[0-9A-Fa-f]+&))*",
            r"(?:\\fn([^\\{}]+)\\b([01]))?$"
        ))
        .unwrap()
    });
    let tags = TAGS.captures(block).ok_or_else(|| {
        error("Use a static centered reference with a position, wrap mode 2 and font size")
    })?;
    let number = |i: usize| {
        tags[i]
            .parse::<u32>()
            .map_err(|_| error("Invalid reference number"))
    };
    let (x, y, font_size) = (number(1)?, number(2)?, number(3)?);
    let (w, h) = frames::play_res(&doc.content)?;
    if x == 0 || y == 0 || x >= w || y >= h || !(1..=1024).contains(&font_size) {
        return Err(error("Invalid reference position or size"));
    }
    let spacing = tags
        .get(4)
        .map(|s| s.as_str().parse::<i32>())
        .transpose()
        .map_err(|_| error("Invalid reference spacing"))?;
    if spacing.is_some_and(|n| !(-50..=200).contains(&n)) {
        return Err(error("Reference spacing must be between -50 and 200"));
    }
    let family = tags.get(5).map(|s| s.as_str().trim().to_owned());
    if family.as_ref().is_some_and(|name| {
        name.is_empty() || name.len() > 128 || name.chars().any(char::is_control)
    }) {
        return Err(error("Invalid reference font name"));
    }
    if family.is_none() && !member.style.eq_ignore_ascii_case(&source.style) {
        return Err(error(
            "An inherited reference font requires the same ASS style",
        ));
    }
    let bold = tags.get(6).map(|s| s.as_str() == "1");
    Ok(Reference {
        position: (x, y),
        font_size,
        spacing,
        family,
        bold,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture(text: &str, source_time: (&str, &str), member_time: (&str, &str)) -> Document {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("continuity.ass");
        let ass = format!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: SIGN,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,{},{},SIGN,,0,0,0,,{}\nDialogue: 0,{},{},SIGN,,0,0,0,,plain\n",
            source_time.0, source_time.1, text, member_time.0, member_time.1
        );
        fs::write(&path, ass).unwrap();
        Document::open(&path).unwrap()
    }

    fn args() -> TypesettingArgs {
        serde_json::from_value(serde_json::json!({
            "ass_path":"x.ass", "expected_revision":"r", "event_id":2
        }))
        .unwrap()
    }

    #[test]
    fn reads_only_safe_static_sign_composition() {
        let doc = fixture(
            r"{\an5\pos(120,240)\q2\fs32\fnArial\b1}Sample",
            ("0:00:01.00", "0:00:02.00"),
            ("0:00:03.00", "0:00:04.00"),
        );
        let result = read(&doc, &args(), 2, 1).unwrap();
        assert_eq!(
            result,
            Reference {
                position: (120, 240),
                font_size: 32,
                spacing: None,
                family: Some("Arial".into()),
                bold: Some(true)
            }
        );
    }

    #[test]
    fn rejects_overlap_ids_non_signs_and_conflicting_tags() {
        let doc = fixture(
            r"{\an5\pos(120,240)\q2\fs32}Sample",
            ("0:00:01.00", "0:00:03.00"),
            ("0:00:02.00", "0:00:04.00"),
        );
        assert!(read(&doc, &args(), 2, 1).is_err());
        assert!(read(&doc, &args(), 0, 1).is_err());

        let doc = fixture(
            r"{\an5\pos(120,240)\q2\fs32\bord2.8\3c&HF4F8FA&\3a&H00&\shad0\1c&H121518&\blur0.4\fnShippori Mincho B1\b0}Sample",
            ("0:00:01.00", "0:00:02.00"),
            ("0:00:03.00", "0:00:04.00"),
        );
        assert!(read(&doc, &args(), 2, 1).is_ok());
    }

    #[test]
    fn rejects_out_of_range_values_and_non_plain_text() {
        for raw in [
            r"{\an5\pos(120,240)\q2\fs32\fnArial\b1\b0}A",
            r"{\an5\pos(120,240)\q2\fs32\fsp300}A",
            r"{\an5\pos(120,240)\q2\fs32\t(\fs90)}A",
            r"{\an5\pos(641,240)\q2\fs32}Sample",
            r"{\an5\pos(120,240)\q2\fs0}Sample",
            r"{\an5\pos(120,240)\q2\fs32}A{\b1}B",
            r"{\an5\pos(120,240)\q2\fs32}A\NB",
        ] {
            let doc = fixture(
                raw,
                ("0:00:01.00", "0:00:02.00"),
                ("0:00:03.00", "0:00:04.00"),
            );
            assert!(read(&doc, &args(), 2, 1).is_err(), "accepted {raw}");
        }
    }
}

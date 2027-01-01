use super::*;

pub(super) fn alpha_bounds(image: &image::RgbaImage) -> Option<PixelRect> {
    let (mut left, mut top, mut right, mut bottom) = (image.width(), image.height(), 0, 0);
    let mut found = false;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel.0[3] != 0 {
            found = true;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
    }
    found.then(|| PixelRect {
        x: left,
        y: top,
        width: right - left + 1,
        height: bottom - top + 1,
    })
}

pub(super) fn within(b: &PixelRect, t: &TargetRect) -> bool {
    b.x >= t.x && b.y >= t.y && b.x + b.width <= t.x + t.width && b.y + b.height <= t.y + t.height
}
pub(super) fn edge(b: &PixelRect, (w, h): (u32, u32)) -> bool {
    b.x == 0 || b.y == 0 || b.x + b.width == w || b.y + b.height == h
}
pub(super) fn isolated(
    doc: &Document,
    lines: &[ass_lines::AssLine],
    id: usize,
    raw: &str,
) -> String {
    let mut out = String::new();
    let mut at = 0;
    for line in lines {
        out.push_str(&doc.content[at..line.full_range.start]);
        if line.id == id {
            out.push_str(&doc.content[line.line_range.start..doc.events[id - 1].text_range.start]);
            out.push_str(raw);
            out.push('\n');
        }
        at = line.full_range.end;
    }
    out.push_str(&doc.content[at..]);
    out
}

pub(super) fn uppercase_visible_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && matches!(chars.peek(), Some('h' | 'n' | 'N')) {
            output.push(ch);
            if let Some(escaped) = chars.next() {
                output.push(escaped);
            }
        } else {
            output.extend(ch.to_uppercase());
        }
    }
    output
}

pub(super) fn candidate(
    raw: &str,
    target: &TargetRect,
    mode: TypesettingMode,
) -> Result<(String, &'static str, String, Option<u32>)> {
    if raw.trim().is_empty() || raw.contains("\\N") || raw.contains("\\n") {
        return Err(error("Use one nonempty line of approved text"));
    }
    if matches!(mode, TypesettingMode::Create) {
        if raw.contains(['{', '}']) {
            return Err(error(
                "Create requires plain text. Preserve existing compositions",
            ));
        }
        let (x, y) = (target.x + target.width / 2, target.y + target.height / 2);
        return Ok((
            format!("{{\\an5\\pos({x},{y})\\q2"),
            "\\fs",
            format!("}}{}", uppercase_visible_text(raw)),
            None,
        ));
    }
    let (tags, text) = raw
        .strip_prefix('{')
        .and_then(|s| s.split_once('}'))
        .ok_or_else(|| error("Adapt requires a positioned sign"))?;
    let supported=regex::Regex::new(r"^(?:\\(?:an[1-9]|pos\(\s*\d+(?:\.\d+)?\s*,\s*\d+(?:\.\d+)?\s*\)|q[0-3]|fs\d+(?:\.\d+)?|(?:bord|shad|blur)\d+(?:\.\d+)?|fn[^\\{}]+|[1-4]?c&H[0-9A-Fa-f]+&))+$").unwrap();
    if text.contains(['{', '}'])
        || text.trim().is_empty()
        || !supported.is_match(tags)
        || tags.matches("\\pos(").count() != 1
        || tags.matches("\\fs").count() > 1
    {
        return Err(error(
            "Only simple static positioned signs support adaptation",
        ));
    }
    let fs = regex::Regex::new(r"\\fs(\d+(?:\.\d+)?)").unwrap();
    if let Some(c) = fs.captures(tags) {
        let size = c.get(1).unwrap();
        let original = size
            .as_str()
            .parse::<f64>()
            .map_err(|_| error("Invalid font size"))?;
        return Ok((
            format!("{{{}", &tags[..size.start()]),
            "",
            format!("{}}}{}", &tags[size.end()..], uppercase_visible_text(text)),
            Some(original.floor() as u32),
        ));
    }
    Ok((
        format!("{{{tags}"),
        "\\fs",
        format!("}}{}", uppercase_visible_text(text)),
        None,
    ))
}

pub(super) fn largest<T>(
    mut lo: u32,
    mut hi: u32,
    mut trial: impl FnMut(u32) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let mut best = None;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        if let Some(value) = trial(mid)? {
            best = Some(value);
            lo = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            hi = mid - 1;
        }
    }
    Ok(best)
}

pub(super) fn top_center_target(size: (u32, u32)) -> TargetRect {
    TargetRect {
        x: size.0 / 20,
        y: size.1 / 24,
        width: size.0 - 2 * (size.0 / 20),
        height: (size.1 / 17).max(15).min(size.1 - size.1 / 24),
    }
}

pub(super) struct FixedTopFit<'a, F> {
    pub(super) id: usize,
    pub(super) prefix: &'a str,
    pub(super) suffix: &'a str,
    pub(super) lo: u32,
    pub(super) hi: u32,
    pub(super) sample_ms: u64,
    pub(super) target: &'a TargetRect,
    pub(super) size: (u32, u32),
    pub(super) obstacles: &'a [collision::Obstacle],
    pub(super) pad: u32,
    pub(super) appearance: &'a typography::Appearance,
    pub(super) draw: &'a F,
}

pub(super) fn fit_fixed_top<F>(
    fit: FixedTopFit<'_, F>,
) -> Result<Option<(TypesettingProposal, PixelRect)>>
where
    F: Fn(usize, &str, u64) -> Result<image::RgbaImage>,
{
    largest(fit.lo, fit.hi, |font_size| {
        let raw_text = format!(
            "{}\\fs{font_size}{}{}",
            fit.prefix,
            fit.appearance.complementary_tags(font_size),
            fit.suffix
        );
        let Some(bounds) = alpha_bounds(&(fit.draw)(fit.id, &raw_text, fit.sample_ms)?) else {
            return Ok(None);
        };
        if !within(&bounds, fit.target) || edge(&bounds, fit.size) {
            return Ok(None);
        }
        if !collision::hits(&bounds, fit.obstacles, fit.pad).is_empty() {
            return Ok(None);
        }
        Ok(Some((
            TypesettingProposal {
                id: fit.id,
                raw_text,
                font_size,
                scale_x: None,
            },
            bounds,
        )))
    })
}

pub(super) fn validate_ids(ids: &[usize], limit: usize) -> Result<()> {
    if ids.is_empty()
        || ids.len() > limit
        || ids
            .iter()
            .enumerate()
            .any(|(i, id)| *id == 0 || *id > limit || ids[..i].contains(id))
    {
        return Err(error("Supply distinct region_ids from the current sample"));
    }
    Ok(())
}

type Proposals = std::collections::BTreeMap<usize, TypesettingProposal>;

pub(super) fn validate_members(
    doc: &Document,
    lines: &[ass_lines::AssLine],
    args: &TypesettingArgs,
    members: &[GroupTarget],
    size: (u32, u32),
    (start, end): (u64, u64),
    check_interval: bool,
) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    let data = global::parse(&doc.content);
    if !data.malformed.is_empty() || !data.duplicate_styles.is_empty() {
        return Err(error(
            "Check ASS formats and duplicate styles before fitting",
        ));
    }
    for member in members {
        if member.event_id == 0 || !seen.insert(member.event_id) {
            return Err(error("Group targets must use distinct existing event IDs"));
        }
        let source = doc
            .events
            .iter()
            .find(|e| e.id == member.event_id)
            .ok_or_else(|| error("Group target references an unknown event ID"))?;
        let mt = &member.target;
        if mt.width == 0
            || mt.height == 0
            || mt.x.saturating_add(mt.width) > size.0
            || mt.y.saturating_add(mt.height) > size.1
        {
            return Err(error("Every group target must fit inside PlayRes"));
        }
        if !collision::is_sign(&source.style, &args.sign_styles) {
            return Err(error("Grouped typography accepts sign events only"));
        }
        if !data
            .styles
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&source.style))
            || lines[member.event_id - 1]
                .value("Effect")
                .is_some_and(|v| !v.is_empty())
        {
            return Err(error("Check group styles and event effects before fitting"));
        }
        candidate(&source.raw_text, &member.target, TypesettingMode::Create)?;
        if check_interval
            && (frames::ms(&source.start)? != start || frames::ms(&source.end)? != end)
        {
            return Err(error("Group events must have matching time intervals"));
        }
    }
    Ok(())
}

pub(super) struct GroupStyle<'a> {
    pub(super) variant: Option<&'a fonts::FontVariant>,
    pub(super) reference: Option<&'a continuity::Reference>,
}

pub(super) fn fit_group(
    args: &TypesettingArgs,
    scene: &pipeline::Scene<'_>,
    members: &[GroupTarget],
    style: GroupStyle<'_>,
    appearances: &std::collections::BTreeMap<usize, typography::Appearance>,
    blocked: impl Fn(usize, &PixelRect) -> bool,
    draw: &impl Fn(usize, &str, u64) -> Result<image::RgbaImage>,
) -> Result<Option<(Proposals, Vec<PixelRect>)>> {
    let (doc, size, sample_ms) = (scene.doc, scene.size, scene.sample_ms);
    let font_variant = style.variant;
    let spacing = style
        .reference
        .and_then(|r| r.spacing)
        .map(|n| format!(r"\fsp{n}"))
        .unwrap_or_default();
    let lo = args.min_font_size.unwrap_or_else(|| {
        let default = (size.1 / 45).max(8);
        if args.batch.is_some() {
            default.min((size.1 / 72).max(8))
        } else {
            default
        }
    });
    let hi = args.max_font_size.unwrap_or_else(|| {
        members
            .iter()
            .map(|g| (g.target.height * 2).min(512))
            .min()
            .unwrap_or(512)
    });
    if lo == 0 || hi > 1024 || lo > hi {
        return Err(error("Use font sizes from 1 to 1024 in ascending order"));
    }
    let hi = style
        .reference
        .map_or(hi, |r| r.font_size.min(args.max_font_size.unwrap_or(1024)));
    if hi < lo {
        return Err(error("The reference size is below the minimum font size"));
    }
    let pad = args.collision_padding;
    let minimum_scale = args.min_scale_x.unwrap_or(100);
    let trial = |font_size| {
        let mut proposals = Proposals::new();
        let mut bounds = Vec::new();
        for member in members {
            let id = member.event_id;
            let target = &member.target;
            let (prefix, tag, suffix, _) =
                candidate(&doc.events[id - 1].raw_text, target, args.mode)?;
            let appearance = appearances
                .get(&id)
                .map(|appearance| {
                    if args.complementary {
                        appearance.complementary_tags(font_size)
                    } else if font_variant.is_some() || style.reference.is_some() {
                        appearance.tags_without_weight()
                    } else {
                        appearance.tags()
                    }
                })
                .unwrap_or_default();
            let make = |scale: u32| -> Result<Option<(TypesettingProposal, PixelRect)>> {
                let scale_x = (scale != 100).then_some(scale);
                let width = scale_x.map(|s| format!(r"\fscx{s}")).unwrap_or_default();
                let variant_tags = font_variant
                    .map(|variant| variant.tags())
                    .unwrap_or_default();
                let raw_text = format!(
                    "{prefix}{tag}{font_size}{width}{spacing}{appearance}{variant_tags}{suffix}"
                );
                let Some(b) = alpha_bounds(&draw(id, &raw_text, sample_ms)?) else {
                    return Ok(None);
                };
                if !within(&b, target)
                    || edge(&b, size)
                    || blocked(id, &b)
                    || bounds
                        .iter()
                        .any(|prior| collision::intersects(prior, &b, pad))
                {
                    return Ok(None);
                }
                Ok(Some((
                    TypesettingProposal {
                        id,
                        raw_text,
                        font_size,
                        scale_x,
                    },
                    b,
                )))
            };
            let fit = match make(100)? {
                Some(ok) => Some(ok),
                None => largest(minimum_scale, 99, make)?,
            };
            let Some((proposal, b)) = fit else {
                return Ok(None);
            };
            proposals.insert(id, proposal);
            bounds.push(b);
        }
        Ok(Some((proposals, bounds)))
    };
    if style.reference.is_some() {
        if let Some(exact) = trial(hi)? {
            return Ok(Some(exact));
        }
        return largest(lo, hi - 1, trial);
    }
    largest(lo, hi, trial)
}

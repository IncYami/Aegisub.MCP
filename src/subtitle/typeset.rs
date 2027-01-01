use super::{Document, Result, collision, error};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::path::Path;
mod batch;
mod continuity;
mod expansion;
mod family;
mod pipeline;
mod typography;
pub use batch::BatchItem;

#[derive(Clone, Copy, Debug, Default, Deserialize, schemars::JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TypesettingMode {
    #[default]
    Inspect,
    Adapt,
    Create,
}

#[derive(Clone, Debug, PartialEq, Deserialize, schemars::JsonSchema, Serialize)]
pub struct TargetRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema, Serialize)]
pub struct GroupTarget {
    pub event_id: usize,
    pub target: TargetRect,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesettingArgs {
    pub ass_path: String,
    /// Optional directory of trusted local fonts. Use the same directory for previews.
    pub fonts_dir: Option<String>,
    /// Font families to compare against the video source in create mode.
    #[serde(default)]
    pub font_candidates: Option<Vec<String>>,
    /// Additional sign style names. Defaults include SIGN, SIGNS, TS and Typesetting.
    #[serde(default)]
    pub sign_styles: Vec<String>,
    /// Minimum gap between signs in PlayRes units. Default: 0.
    #[serde(default)]
    pub collision_padding: u32,
    /// Exclude only intentional overlaps, such as the selected sign's own mask.
    #[serde(default)]
    pub allow_overlap_ids: Vec<usize>,
    pub expected_revision: String,
    pub event_id: usize,
    /// Create one coordinated typography proposal for these events. The first event must match event_id.
    #[serde(default)]
    pub group_targets: Vec<GroupTarget>,
    /// Plan 1 to 16 static signs together in create mode. Set video_path and either generate_mask or complementary.
    pub batch: Option<Vec<BatchItem>>,
    /// Use a known rectangle in PlayRes units or supply video_path for detection.
    pub target: Option<TargetRect>,
    pub video_path: Option<String>,
    /// Track one sign across seven video samples. Use only with create or inspect.
    #[serde(default)]
    pub track_motion: bool,
    /// Propose a base drawing and optional overlays for static gradients and fine textures.
    #[serde(default)]
    pub generate_mask: bool,
    /// Place translated lettering near the source sign without a mask.
    #[serde(default)]
    pub complementary: bool,
    /// For one complementary sign, reuse the style and anchor of a static sign from another scene.
    pub reference_id: Option<usize>,
    /// Optional source lettering bounds in PlayRes units. Defaults to the selected region.
    pub mask_target: Option<TargetRect>,
    /// Optional 1-based candidate ID from the same video and sample.
    pub region_id: Option<usize>,
    /// Inspect static masks for several confirmed IDs at the same sample. Set generate_mask.
    pub region_ids: Option<Vec<usize>>,
    /// Sample within the event on the subtitle timeline. Defaults to the midpoint.
    pub sample_ms: Option<u64>,
    #[serde(default)]
    pub offset_ms: i64,
    /// For create only, allow a narrower width if no font size fits. Use 90 to 100 percent.
    pub min_scale_x: Option<u32>,
    pub min_font_size: Option<u32>,
    pub max_font_size: Option<u32>,
    #[serde(default)]
    pub mode: TypesettingMode,
}

#[derive(Clone, Debug, Serialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct TypesettingProposal {
    pub raw_text: String,
    pub id: usize,
    pub font_size: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct TypesettingResult {
    pub revision: String,
    pub event_id: usize,
    pub mode: TypesettingMode,
    pub target: Option<TargetRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_target: Option<TargetRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detection: Option<super::detection::Detection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<super::motion::Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<super::mask_plan::Proposal>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub masks: std::collections::BTreeMap<usize, super::mask_plan::Proposal>,
    pub bounds: Option<PixelRect>,
    pub fits: bool,
    pub sample_ms: u64,
    pub clipping_risk: bool,
    pub overlaps: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<TypesettingProposal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_variant: Option<super::font_collect::FontVariant>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub group_proposals: std::collections::BTreeMap<usize, TypesettingProposal>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub batch_results: std::collections::BTreeMap<usize, pipeline::Placement>,
    pub warnings: Vec<String>,
}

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

fn within(b: &PixelRect, t: &TargetRect) -> bool {
    b.x >= t.x && b.y >= t.y && b.x + b.width <= t.x + t.width && b.y + b.height <= t.y + t.height
}
fn edge(b: &PixelRect, (w, h): (u32, u32)) -> bool {
    b.x == 0 || b.y == 0 || b.x + b.width == w || b.y + b.height == h
}
fn isolated(doc: &Document, lines: &[super::ass_lines::AssLine], id: usize, raw: &str) -> String {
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

fn uppercase_visible_text(text: &str) -> String {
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

fn candidate(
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

fn largest<T>(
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

fn top_center_target(size: (u32, u32)) -> TargetRect {
    TargetRect {
        x: size.0 / 20,
        y: size.1 / 24,
        width: size.0 - 2 * (size.0 / 20),
        height: (size.1 / 17).max(15).min(size.1 - size.1 / 24),
    }
}

struct FixedTopFit<'a, F> {
    id: usize,
    prefix: &'a str,
    suffix: &'a str,
    lo: u32,
    hi: u32,
    sample_ms: u64,
    target: &'a TargetRect,
    size: (u32, u32),
    obstacles: &'a [collision::Obstacle],
    pad: u32,
    appearance: &'a typography::Appearance,
    draw: &'a F,
}

fn fit_fixed_top<F>(fit: FixedTopFit<'_, F>) -> Result<Option<(TypesettingProposal, PixelRect)>>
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

fn validate_ids(ids: &[usize], limit: usize) -> Result<()> {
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

fn validate_members(
    doc: &Document,
    lines: &[super::ass_lines::AssLine],
    args: &TypesettingArgs,
    members: &[GroupTarget],
    size: (u32, u32),
    (start, end): (u64, u64),
    check_interval: bool,
) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    let data = super::global::parse(&doc.content);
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
            && (super::frames::ms(&source.start)? != start
                || super::frames::ms(&source.end)? != end)
        {
            return Err(error("Group events must have matching time intervals"));
        }
    }
    Ok(())
}

struct GroupStyle<'a> {
    variant: Option<&'a super::font_collect::FontVariant>,
    reference: Option<&'a continuity::Reference>,
}

fn fit_group(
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

pub fn analyze_typesetting(mut args: TypesettingArgs) -> Result<TypesettingResult> {
    let path = Path::new(&args.ass_path);
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("ass"))
    {
        return Err(error("Expected an .ass file"));
    }
    let doc = Document::open(path)?;
    if doc.revision != args.expected_revision {
        return Err(error("Supply the current expected_revision"));
    }
    if let Some(scale) = args.min_scale_x
        && (!(90..=100).contains(&scale) || !matches!(args.mode, TypesettingMode::Create))
    {
        return Err(error("Only create accepts min_scale_x from 90 to 100"));
    }
    let size = super::frames::play_res(&doc.content)?;
    let lines = super::ass_lines::dialogue_lines(&doc.content)?;
    if lines.len() != doc.events.len() {
        return Err(error("Inconsistent ASS event layout"));
    }
    let event = doc
        .events
        .iter()
        .find(|e| e.id == args.event_id)
        .ok_or_else(|| error("Unknown event ID"))?;
    if args.font_candidates.is_some()
        && (!matches!(args.mode, TypesettingMode::Create) || args.video_path.is_none())
    {
        return Err(error("font_candidates requires create mode and video_path"));
    }
    if let Some(list) = &args.font_candidates {
        super::font_collect::validate_candidates(list).map_err(error)?;
    }
    if args.collision_padding > size.0.max(size.1) {
        return Err(error("Collision padding exceeds PlayRes"));
    }
    let fonts = super::render::LocalFonts::new(args.fonts_dir.as_deref())?;
    let start = super::frames::ms(&event.start)?;
    let end = super::frames::ms(&event.end)?;
    if start >= end {
        return Err(error("Expected a positive event duration"));
    }
    let sample_ms = args.sample_ms.unwrap_or(start + (end - start) / 2);
    if !(start..end).contains(&sample_ms) {
        return Err(error("Choose sample_ms inside the event"));
    }
    let single_complement = args.complementary && args.batch.is_none();
    if args.reference_id.is_some() && !single_complement {
        return Err(error(
            "Use reference_id with a single complementary sign or set it on each batch item",
        ));
    }
    if args.complementary {
        if !matches!(args.mode, TypesettingMode::Create)
            || args.video_path.is_none()
            || args.generate_mask
            || args.track_motion
            || !args.group_targets.is_empty()
            || args.region_ids.is_some()
            || args.mask_target.is_some()
        {
            return Err(error(
                "Complementary placement requires create, video_path, no mask, and one source per item",
            ));
        }
        if args.batch.is_none() {
            if args.target.is_some() == args.region_id.is_some() {
                return Err(error(
                    "Complementary placement requires target or region_id",
                ));
            }
            let item = BatchItem {
                event_id: args.event_id,
                reference_id: args.reference_id.take(),
                region_id: args.region_id.take(),
                mask_target: args.target.take(),
                target: None,
                match_typography: Some(true),
                group: None,
            };
            args.batch = Some(vec![item]);
        }
    }
    let plan = pipeline::Scene {
        doc: &doc,
        lines: &lines,
        size,
        interval: (start, end),
        sample_ms,
        fonts: &fonts,
    };
    if let Some(items) = &args.batch {
        let mut result = plan.analyze(&args, items)?;
        if single_complement {
            result.proposal = result
                .batch_results
                .remove(&args.event_id)
                .map(|item| item.proposal);
        }
        if Document::open(path)?.revision != doc.revision {
            return Err(error("Revision changed during batch analysis"));
        }
        return Ok(result);
    }
    let grouped = !args.group_targets.is_empty();
    if grouped {
        if !matches!(args.mode, TypesettingMode::Create)
            || !(2..=8).contains(&args.group_targets.len())
            || args.group_targets[0].event_id != args.event_id
            || (args.video_path.is_some() && args.font_candidates.is_none())
            || args.target.is_some()
        {
            return Err(error(
                "Grouped typography requires create, 2 to 8 targets, the primary event first, and per-event targets only",
            ));
        }
        validate_members(
            &doc,
            &lines,
            &args,
            &args.group_targets,
            size,
            (start, end),
            true,
        )?;
        if args.track_motion
            || args.generate_mask
            || args.region_id.is_some()
            || args.region_ids.is_some()
            || args.mask_target.is_some()
        {
            return Err(error(
                "Grouped typography cannot use tracking, masks, or detected regions",
            ));
        }
    }
    if let Some(ids) = &args.region_ids {
        if !args.generate_mask
            || !matches!(args.mode, TypesettingMode::Inspect)
            || args.track_motion
            || args.region_id.is_some()
            || args.mask_target.is_some()
            || args.target.is_some()
        {
            return Err(error(
                "Use region_ids only for static mask inspection with video_path and generate_mask. Omit region_id, target and mask_target",
            ));
        }
        validate_ids(ids, super::detection::MAX_REGIONS)?;
    }
    if args.mask_target.is_some() && !args.generate_mask {
        return Err(error("mask_target requires generate_mask"));
    }
    if args.generate_mask && args.video_path.is_none() {
        return Err(error("Mask analysis requires video_path"));
    }
    if args.target.is_some() && args.generate_mask {
        if args.region_id.is_some() || args.track_motion {
            return Err(error(
                "Use a detected region for tracking or omit region_id and track_motion",
            ));
        }
    } else if !grouped && args.target.is_some() == args.video_path.is_some() {
        return Err(error("Supply either target or video_path"));
    }
    if args.video_path.is_none() && (args.region_id.is_some() || args.offset_ms != 0) {
        return Err(error("region_id and offset_ms require video_path"));
    }
    if args.video_path.is_some() && matches!(args.mode, TypesettingMode::Adapt) {
        return Err(error("Use a confirmed target for explicit adaptation"));
    }
    if matches!(args.mode, TypesettingMode::Create) && event.raw_text.contains(['{', '}']) {
        return Err(error(
            "Create requires plain text. Preserve existing compositions",
        ));
    }
    if args.track_motion && (args.video_path.is_none() || args.min_scale_x.is_some()) {
        return Err(error(
            "Tracking requires video_path and cannot use min_scale_x",
        ));
    }
    let (mut detection, frame) = match args.video_path.as_deref() {
        None => (None, None),
        Some(video) if args.target.is_some() || grouped => (
            None,
            Some(super::detection::sample(video, sample_ms, args.offset_ms)?.1),
        ),
        Some(video) => {
            let (d, f) =
                super::detection::detect(video, sample_ms, args.offset_ms, size, args.region_id)?;
            (Some(d), Some(f))
        }
    };
    let mut masks = std::collections::BTreeMap::new();
    let mut warnings = Vec::new();
    if let Some(ids) = &args.region_ids {
        let d = detection
            .as_mut()
            .ok_or_else(|| error("Batch inspection requires video detection"))?;
        validate_ids(ids, d.candidates.len())?;
        d.selected_id = None;
        let mut cache = std::collections::BTreeMap::new();
        for &id in ids {
            let plan = super::mask_plan::Request {
                video: args.video_path.as_deref().unwrap(),
                offset: args.offset_ms,
                size,
                interval: (start, end),
                anchor: sample_ms,
                source: &d.candidates[id - 1].target,
                motion: None,
            };
            match plan.propose(frame.as_ref().unwrap(), &mut cache)? {
                Ok(mask) => {
                    masks.insert(id, mask);
                }
                Err(reason) => warnings.push(format!("Region {id}: no mask proposed. {reason}")),
            }
        }
    }
    let selected = detection.as_ref().and_then(|d| d.selected());
    let group_primary_target = args.group_targets.first().map(|g| &g.target);
    let Some(t) = args
        .target
        .as_ref()
        .or_else(|| selected.map(|s| &s.target))
        .or(group_primary_target)
    else {
        if Document::open(path)?.revision != doc.revision {
            return Err(error("Revision changed during detection"));
        }
        let message = if args.region_ids.is_some() {
            "Check each returned mask against the source. Fit translated lettering separately."
        } else if detection.as_ref().is_some_and(|d| d.candidates.is_empty()) {
            "No text region found. Try another sample or supply a target."
        } else {
            "Check the candidates. Supply region_id for the same sample or a manual target."
        };
        warnings.push(message.into());
        return Ok(TypesettingResult {
            revision: doc.revision,
            event_id: event.id,
            mode: args.mode,
            target: None,
            source_target: None,
            motion: None,
            mask: None,
            detection,
            fits: false,
            clipping_risk: false,
            sample_ms,
            bounds: None,
            proposal: None,
            font_family: None,
            font_variant: None,
            group_proposals: std::collections::BTreeMap::new(),
            overlaps: vec![],
            batch_results: Default::default(),
            warnings,
            masks,
        });
    };
    if t.width == 0
        || t.height == 0
        || t.x.saturating_add(t.width) > size.0
        || t.y.saturating_add(t.height) > size.1
    {
        return Err(error("Target must fit inside PlayRes"));
    }
    let chosen_variant = if let Some(candidates) = &args.font_candidates {
        let frame = frame
            .as_ref()
            .ok_or_else(|| error("font_candidates requires a sampled video frame"))?;
        let members = if grouped {
            args.group_targets
                .iter()
                .map(|member| (member.event_id, member.target.clone()))
                .collect::<Vec<_>>()
        } else {
            vec![(event.id, args.mask_target.as_ref().unwrap_or(t).clone())]
        };
        Some(family::choose_variant(
            &plan, candidates, &args, &members, frame,
        )?)
    } else {
        None
    };
    let motion = if args.track_motion {
        let (Some(video), Some(first), Some(frame)) =
            (args.video_path.as_deref(), selected, frame.as_ref())
        else {
            return Err(error("Select a video region to track"));
        };
        Some(super::motion::track(
            video,
            args.offset_ms,
            size,
            (start, end),
            sample_ms,
            first,
            frame,
        )?)
    } else {
        None
    };
    let unsupported_motion = motion.as_ref().is_some_and(|track| !track.supported);
    if let Some(warning) = motion.as_ref().and_then(|track| track.warning.as_ref()) {
        warnings.push(warning.clone());
    }
    let mut mask = None;
    if args.generate_mask && !unsupported_motion {
        let source = args.mask_target.as_ref().unwrap_or(t);
        if source.width == 0
            || source.height == 0
            || source.x.saturating_add(source.width) > size.0
            || source.y.saturating_add(source.height) > size.1
        {
            return Err(error("Mask target must fit inside PlayRes"));
        }
        let plan = super::mask_plan::Request {
            video: args.video_path.as_deref().unwrap(),
            offset: args.offset_ms,
            size,
            interval: (start, end),
            anchor: sample_ms,
            source,
            motion: motion.as_ref(),
        };
        match plan.propose(
            frame.as_ref().unwrap(),
            &mut std::collections::BTreeMap::new(),
        )? {
            Ok(value) => {
                mask = Some(value);
            }
            Err(reason) => warnings.push(format!("No mask proposed. {reason}")),
        }
    }
    drop(frame);
    let draw = |id, raw: &str, time| plan.draw_sign(id, raw, time, None);
    let pad = args.collision_padding;
    let mut allowed = args.allow_overlap_ids.clone();
    allowed.extend(args.group_targets.iter().skip(1).map(|g| g.event_id));
    let obstacles = collision::sample(
        &doc,
        event.id,
        (start, end),
        &allowed,
        &args.sign_styles,
        motion.is_some(),
        &draw,
    )?;
    let mut bounds = alpha_bounds(&draw(event.id, &event.raw_text, sample_ms)?);
    let mut overlaps = if collision::animated(&event.raw_text) {
        collision::moving_hits(&obstacles, pad, |time| {
            draw(event.id, &event.raw_text, time)
        })?
    } else {
        bounds
            .as_ref()
            .map(|b| collision::hits(b, &obstacles, pad))
            .unwrap_or_default()
    };
    if !obstacles.is_empty() {
        warnings.push("Collision checks use isolated event bounds at sampled times. Verify automatic stacking and animated layers in the composite.".into());
    }
    let draw = |id, raw: &str, time| plan.draw_sign(id, raw, time, chosen_variant.as_ref());
    let mut proposal = None;
    let mut group_proposals = std::collections::BTreeMap::new();
    let mut fit_failed = unsupported_motion;
    let mut used_top_fallback = false;
    let fits = |b: &PixelRect| within(b, t) && !edge(b, size);
    if grouped {
        let attempt = fit_group(
            &args,
            &plan,
            &args.group_targets,
            GroupStyle {
                variant: chosen_variant.as_ref(),
                reference: None,
            },
            &Default::default(),
            |_, b| !collision::hits(b, &obstacles, pad).is_empty(),
            &draw,
        )?;
        if let Some((proposals, b)) = attempt {
            bounds = b.into_iter().next();
            proposal = proposals.get(&event.id).cloned();
            group_proposals = proposals;
            overlaps.clear();
        } else {
            fit_failed = true;
            warnings.push("No common font size fits. Check the spacing or split long labels at a phrase boundary.".into());
        }
    } else if !matches!(args.mode, TypesettingMode::Inspect) && !unsupported_motion {
        let data = super::global::parse(&doc.content);
        if !data.malformed.is_empty()
            || !data.duplicate_styles.is_empty()
            || lines[event.id - 1]
                .value("Effect")
                .is_some_and(|v| !v.is_empty())
        {
            return Err(error(
                "Check ASS formats, duplicate styles and event effects before fitting",
            ));
        }
        let style = data
            .styles
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&event.style))
            .ok_or_else(|| error("Missing event style"))?;
        let (mut prefix, tag, suffix, original) = candidate(&event.raw_text, t, args.mode)?;
        if let Some(sign) = selected {
            if let Some(track) = &motion {
                let color = sign.ass_tags.split("\\frz").next().unwrap_or_default();
                prefix = format!("{{\\an5\\q2{color}{}", track.tags);
            } else {
                prefix.push_str(&sign.ass_tags);
            }
            if mask.is_none() {
                warnings.push("The source lettering remains visible. Check the composite before applying this proposal.".into());
            }
        }
        if let Some(variant) = chosen_variant.as_ref() {
            prefix.push_str(&variant.tags());
        }
        let mut lo = args.min_font_size.unwrap_or((size.1 / 45).max(8));
        let mut hi = args.max_font_size.unwrap_or((t.height * 2).min(512));
        if lo == 0 || lo > 1024 || hi > 1024 || args.max_font_size.is_some() && lo > hi {
            return Err(error("Use font sizes from 1 to 1024 in ascending order"));
        }
        let adapt = matches!(args.mode, TypesettingMode::Adapt);
        if adapt {
            let prior = original
                .or_else(|| {
                    style
                        .fields
                        .get("fontsize")?
                        .parse::<f64>()
                        .ok()
                        .map(|n| n.floor() as u32)
                })
                .ok_or_else(|| error("Missing original font size"))?;
            if args.min_font_size.is_none() && prior > 0 {
                lo = lo.min(prior);
            }
            hi = hi.min(prior);
        }
        let needs_case = event
            .raw_text
            .rsplit('}')
            .next()
            .is_some_and(|s| uppercase_visible_text(s) != s);
        if !adapt || needs_case || !overlaps.is_empty() || !bounds.as_ref().is_some_and(fits) {
            let minimum = lo;
            let mut blocked = std::collections::BTreeSet::new();
            let mut trial = |font_size: u32, scale_x: Option<u32>| -> Result<Option<_>> {
                let scale = scale_x.map(|x| format!("\\fscx{x}")).unwrap_or_default();
                let mut raw_text = format!("{prefix}{tag}{font_size}{scale}{suffix}");
                let Some(mut b) = alpha_bounds(&draw(event.id, &raw_text, sample_ms)?).filter(fits)
                else {
                    return Ok(None);
                };
                let hits = collision::hits(&b, &obstacles, pad);
                if motion.is_none() && !hits.is_empty() {
                    blocked.extend(hits);
                    if adapt {
                        return Ok(None);
                    }
                    let Some((dx, dy)) = collision::relocate(&b, t, &obstacles, pad) else {
                        return Ok(None);
                    };
                    let (x, y) = ((t.x + t.width / 2) as i32, (t.y + t.height / 2) as i32);
                    raw_text = raw_text.replacen(
                        &format!(r"\pos({x},{y})"),
                        &format!(r"\pos({},{})", x + dx, y + dy),
                        1,
                    );
                    let Some(shifted) =
                        alpha_bounds(&draw(event.id, &raw_text, sample_ms)?).filter(fits)
                    else {
                        return Ok(None);
                    };
                    if !collision::hits(&shifted, &obstacles, pad).is_empty() {
                        return Ok(None);
                    }
                    b = shifted;
                }
                Ok(Some((
                    TypesettingProposal {
                        id: event.id,
                        raw_text,
                        font_size,
                        scale_x,
                    },
                    b,
                )))
            };
            let mut best = largest(lo, hi, |n| trial(n, None))?;
            if best.is_none()
                && let Some(left) = args.min_scale_x
            {
                best = largest(left, 99, |n| trial(minimum, Some(n)))?;
            }
            // Test the other samples only for the winning size. If it fails,
            // repeat the search below that size with all samples enabled.
            if let Some(track) = &motion
                && let Some(initial) = best.take()
            {
                let mut moving_blocked = std::collections::BTreeSet::new();
                let mut valid = |raw: &str| -> Result<bool> {
                    for sample in &track.samples {
                        if sample.time_ms == sample_ms {
                            continue;
                        }
                        let check = draw(event.id, raw, sample.time_ms)?;
                        if !alpha_bounds(&check)
                            .is_some_and(|b| within(&b, &sample.target) && !edge(&b, size))
                        {
                            return Ok(false);
                        }
                    }
                    let hits =
                        collision::moving_hits(&obstacles, pad, |time| draw(event.id, raw, time))?;
                    let clear = hits.is_empty();
                    moving_blocked.extend(hits);
                    Ok(clear)
                };
                best = if valid(&initial.0.raw_text)? {
                    Some(initial)
                } else {
                    largest(minimum, initial.0.font_size - 1, |n| {
                        let fit = trial(n, None)?;
                        if let Some((p, _)) = &fit
                            && !valid(&p.raw_text)?
                        {
                            return Ok(None);
                        }
                        Ok(fit)
                    })?
                };
                blocked.extend(moving_blocked);
            }
            if best.is_none()
                && motion.as_ref().is_some_and(|track| track.supported)
                && selected.is_some()
                && collision::is_sign(&event.style, &args.sign_styles)
            {
                let top = top_center_target(size);
                let (x, y) = (top.x + top.width / 2, top.y + top.height / 2);
                let track = motion.as_ref().unwrap();
                let video = args.video_path.as_deref().unwrap();
                let top_frames = track
                    .samples
                    .iter()
                    .map(|sample| {
                        super::render::render(
                            Some(video),
                            None,
                            sample.time_ms,
                            args.offset_ms,
                            size.0,
                            size.1,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                let appearance = typography::complementary(top_frames.iter(), size, &top);
                let variant_tags = chosen_variant
                    .as_ref()
                    .map_or_else(String::new, |variant| variant.tags());
                let top_prefix = format!("{{\\an5\\pos({x},{y})\\q2{variant_tags}");
                if let Some(fitted) = fit_fixed_top(FixedTopFit {
                    id: event.id,
                    prefix: &top_prefix,
                    suffix: &suffix,
                    lo,
                    hi,
                    sample_ms,
                    target: &top,
                    size,
                    obstacles: &obstacles,
                    pad,
                    appearance: &appearance,
                    draw: &draw,
                })? {
                    best = Some(fitted);
                    used_top_fallback = true;
                    mask = None;
                    warnings.push("The moving sign does not fit near its source. Used fixed top-center placement; the source lettering remains visible. Preview the composite across the full shot.".into());
                }
            }
            if let Some((p, b)) = best {
                proposal = Some(p);
                bounds = Some(b);
                overlaps.clear();
            } else {
                fit_failed = true;
                overlaps.extend(blocked);
                overlaps.sort_unstable();
                overlaps.dedup();
                warnings.push("No safe fit in the requested size range".into());
            }
        }
    }

    if !overlaps.is_empty() {
        warnings.push(
            "Event bounds conflict at the requested clearance. Check the listed event IDs.".into(),
        );
    }
    if bounds.is_none() {
        warnings.push("No visible pixels at this sample".into());
    }
    if Document::open(path)?.revision != doc.revision {
        return Err(error("Revision changed during analysis"));
    }
    if mask.is_some() {
        warnings.push("Preview the mask below the lettering. Check nearby artwork and unsampled frames before use.".into());
    }
    let output_target = if used_top_fallback {
        top_center_target(size)
    } else {
        t.clone()
    };
    let output_fits = !fit_failed
        && overlaps.is_empty()
        && bounds
            .as_ref()
            .is_some_and(|b| within(b, &output_target) && !edge(b, size));
    Ok(TypesettingResult {
        revision: doc.revision,
        event_id: event.id,
        mode: args.mode,
        target: Some(output_target),
        source_target: None,
        fits: output_fits,
        motion,
        mask,
        masks,
        clipping_risk: bounds.as_ref().is_none_or(|b| edge(b, size)),
        detection,
        sample_ms,
        bounds,
        proposal,
        font_family: chosen_variant
            .as_ref()
            .map(|variant| variant.family.clone()),
        font_variant: chosen_variant,
        group_proposals,
        batch_results: Default::default(),
        overlaps,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_ids_must_match_distinct_regions() {
        for ids in [vec![], vec![0], vec![2, 2], vec![1, 4]] {
            assert!(validate_ids(&ids, 3).is_err());
        }
        assert!(validate_ids(&[3, 1], 3).is_ok());
    }

    #[test]
    fn libass_fits_a_new_sign_without_changing_the_script() {
        use crate::subtitle::{AssTemplateOptions, create_ass};
        if !std::process::Command::new("ffmpeg")
            .arg("-filters")
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sign's [1].ass");
        let path = file.to_str().unwrap();
        create_ass(
            path,
            &AssTemplateOptions {
                title: "Sign".into(),
                play_res_x: 320,
                play_res_y: 180,
                font_name: "Arial".into(),
                font_size: Some(24),
            },
        )
        .unwrap();
        let mut content = std::fs::read_to_string(path).unwrap();
        content.push_str("Dialogue: 0,0:00:00.20,0:00:00.80,Default,,0,0,0,,Cafe\n");
        std::fs::write(path, &content).unwrap();
        let revision = crate::subtitle::ass::hash(content.as_bytes());
        let args = TypesettingArgs {
            ass_path: path.into(),
            fonts_dir: None,
            font_candidates: None,
            collision_padding: 0,
            allow_overlap_ids: vec![],
            sign_styles: vec![],
            expected_revision: revision.clone(),
            event_id: 1,
            group_targets: vec![],
            batch: None,
            mode: TypesettingMode::Create,
            video_path: None,
            track_motion: false,
            generate_mask: false,
            complementary: false,
            reference_id: None,
            mask_target: None,
            region_id: None,
            region_ids: None,
            offset_ms: 0,
            sample_ms: None,
            target: Some(TargetRect {
                x: 40,
                y: 40,
                width: 240,
                height: 80,
            }),
            min_font_size: Some(24),
            max_font_size: Some(24),
            min_scale_x: None,
        };
        let report = analyze_typesetting(args).unwrap();
        assert!(report.fits);
        assert!(report.proposal.unwrap().raw_text.ends_with("}CAFE"));
        let frames=crate::subtitle::render_frames(serde_json::from_value(serde_json::json!({
            "ass_path":path,"expected_revision":revision,"mode":"subtitles","timestamps_ms":[199,200,800],"include_images":true
        })).unwrap()).unwrap();
        let visible: Vec<_> = frames
            .images
            .iter()
            .map(|bytes| {
                alpha_bounds(&image::load_from_memory(bytes).unwrap().to_rgba8()).is_some()
            })
            .collect();
        assert_eq!(visible, [false, true, false]);
        assert_eq!(std::fs::read_to_string(path).unwrap(), content);
    }

    #[test]
    fn collisions_move_a_new_sign_or_withhold_the_proposal() {
        if !std::process::Command::new("ffmpeg")
            .arg("-filters")
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("overlap.ass");
        crate::subtitle::create_ass(
            path.to_str().unwrap(),
            &crate::subtitle::AssTemplateOptions {
                title: "Overlap".into(),
                play_res_x: 320,
                play_res_y: 180,
                font_name: "Arial".into(),
                font_size: Some(24),
            },
        )
        .unwrap();
        let mut script = std::fs::read_to_string(&path).unwrap();
        let events = script.find("[Events]").unwrap();
        for style in ["SIGN", "SIGNS", "TS", "Typesetting"] {
            script.insert_str(events,&format!("Style: {style},Arial,24,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n"));
        }
        script.push_str("Dialogue: 1,0:00:00.00,0:00:01.00,SIGN,,0,0,0,,Exit\n");
        script.push_str(
            "Dialogue: 2,0:00:00.80,0:00:01.20,SIGNS,,0,0,0,,{\\an5\\pos(160,90)}BLOCK\n",
        );
        script.push_str(
            "Dialogue: 2,0:00:00.80,0:00:01.20,TS,,0,0,0,,{\\an5\\pos(160,90)}ALSO BLOCK\n",
        );
        script.push_str(
            "Dialogue: 2,0:00:00.80,0:00:01.20,Typesetting,,0,0,0,,{\\an5\\pos(160,90)}ALSO BLOCK\n",
        );
        script.push_str(
            "Dialogue: 2,0:00:00.80,0:00:01.20,Default,,0,0,0,,{\\an5\\pos(160,90)}SPEECH\n",
        );
        script
            .push_str("Dialogue: 1,0:00:01.00,0:00:02.00,SIGN,,0,0,0,,{\\an5\\pos(160,90)}AFTER\n");
        std::fs::write(&path, &script).unwrap();
        let analyze = |height, allowed: Vec<usize>| {
            analyze_typesetting(serde_json::from_value(serde_json::json!({
            "ass_path":path,"expected_revision":super::super::ass::hash(script.as_bytes()),"event_id":1,
            "mode":"create","target":{"x":115,"y":90-height/2,"width":90,"height":height},
            "min_font_size":22,"max_font_size":22,"collision_padding":3,"allow_overlap_ids":allowed
        })).unwrap()).unwrap()
        };
        let blocked = analyze(32, vec![]);
        assert!(!blocked.fits && blocked.proposal.is_none());
        assert_eq!(blocked.overlaps, [2, 3, 4]);
        let shifted = analyze(140, vec![]);
        assert!(shifted.fits && shifted.overlaps.is_empty());
        assert!(!shifted.proposal.unwrap().raw_text.contains(r"\pos(160,90)"));
        assert!(
            analyze(32, vec![2, 3, 4])
                .proposal
                .unwrap()
                .raw_text
                .contains(r"\pos(160,90)")
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), script);
    }
    #[test]
    fn alpha_is_measured_inclusively() {
        let mut img = image::RgbaImage::new(12, 10);
        assert!(alpha_bounds(&img).is_none());
        img.put_pixel(2, 3, image::Rgba([0, 0, 0, 255]));
        img.put_pixel(9, 7, image::Rgba([0, 0, 0, 1]));
        let b = alpha_bounds(&img).unwrap();
        assert_eq!((b.x, b.y, b.width, b.height), (2, 3, 8, 5));
    }

    #[test]
    fn create_protects_existing_compositions() {
        let t = TargetRect {
            x: 20,
            y: 30,
            width: 120,
            height: 40,
        };
        let sign = r"{\pos(30,40)\fs24\bord2}Cafe";
        assert!(candidate(sign, &t, TypesettingMode::Create).is_err());
        assert!(candidate(r"{\move(1,2,3,4)}Cafe", &t, TypesettingMode::Adapt).is_err());
        let (a, b, c, _) = candidate(sign, &t, TypesettingMode::Adapt).unwrap();
        assert_eq!(format!("{a}{b}18{c}"), r"{\pos(30,40)\fs18\bord2}CAFE");
        let (a, b, c, _) = candidate(r"café\h da", &t, TypesettingMode::Create).unwrap();
        assert_eq!(
            format!("{a}{b}18{c}"),
            r"{\an5\pos(80,50)\q2\fs18}CAFÉ\h DA"
        );
        let adapted = candidate(
            r"{\pos(30,40)\fs24}ação\h teste",
            &t,
            TypesettingMode::Adapt,
        )
        .unwrap();
        assert_eq!(
            format!("{}{}18{}", adapted.0, adapted.1, adapted.2),
            r"{\pos(30,40)\fs18}AÇÃO\h TESTE"
        );
        assert_eq!(
            uppercase_visible_text(r"às\hvezes\Nação"),
            r"ÀS\hVEZES\NAÇÃO"
        );
    }

    #[test]
    fn fixed_top_fallback_uses_static_uppercase_text_and_checks_the_target() {
        let size = (320, 180);
        let target = top_center_target(size);
        let draw = |_: usize, raw: &str, _: u64| {
            assert!(raw.contains(r"\an5\pos(160,"));
            assert!(raw.contains(r"\fs18"));
            assert!(!raw.contains(r"\move(") && !raw.contains(r"\t("));
            assert!(raw.ends_with("}LABEL"));
            let mut image = image::RgbaImage::new(size.0, size.1);
            for y in 12..20 {
                for x in 145..175 {
                    image.put_pixel(x, y, image::Rgba([255; 4]));
                }
            }
            Ok(image)
        };
        let appearance = typography::complementary(std::iter::empty(), size, &target);
        let fitted = fit_fixed_top(FixedTopFit {
            id: 7,
            prefix: r"{\an5\pos(160,16)\q2",
            suffix: "}LABEL",
            lo: 18,
            hi: 18,
            sample_ms: 500,
            target: &target,
            size,
            obstacles: &[],
            pad: 0,
            appearance: &appearance,
            draw: &draw,
        })
        .unwrap()
        .unwrap();
        assert_eq!(fitted.0.id, 7);
        assert_eq!(fitted.0.font_size, 18);
        assert!(within(&fitted.1, &target));
    }
}

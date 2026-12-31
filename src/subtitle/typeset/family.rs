use super::*;
use crate::subtitle::font_collect;

#[derive(Clone, Copy)]
struct InkFeatures {
    density: f64,
    edge_ratio: f64,
    ink_height: f64,
    horizontal_ratio: f64,
    vertical_ratio: f64,
}

fn ink_features(mask: &[bool], width: usize, height: usize) -> Option<InkFeatures> {
    let mut left = width;
    let mut top = height;
    let mut right = 0;
    let mut bottom = 0;
    let mut ink = 0usize;
    for y in 0..height {
        for x in 0..width {
            if mask[y * width + x] {
                ink += 1;
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
            }
        }
    }
    if ink == 0 {
        return None;
    }
    let w = right - left + 1;
    let h = bottom - top + 1;
    let mut horizontal = 0usize;
    let mut vertical = 0usize;
    for y in top..=bottom {
        for x in left..=right {
            let here = mask[y * width + x];
            if here {
                horizontal += usize::from(x == left) + usize::from(x == right);
                vertical += usize::from(y == top) + usize::from(y == bottom);
            }
            if x < right && here != mask[y * width + x + 1] {
                horizontal += 1;
            }
            if y < bottom && here != mask[(y + 1) * width + x] {
                vertical += 1;
            }
        }
    }
    let area = (w * h).max(1) as f64;
    let perimeter_edges = (horizontal + vertical).max(1) as f64;
    Some(InkFeatures {
        density: ink as f64 / area,
        edge_ratio: perimeter_edges / ink as f64 * h as f64,
        ink_height: h as f64,
        horizontal_ratio: horizontal as f64 / perimeter_edges,
        vertical_ratio: vertical as f64 / perimeter_edges,
    })
}

fn reference_features(
    frame: &image::RgbaImage,
    target: &TargetRect,
    play_res: (u32, u32),
) -> Option<InkFeatures> {
    if target.x.saturating_add(target.width) > play_res.0
        || target.y.saturating_add(target.height) > play_res.1
    {
        return None;
    }
    let sx = frame.width() as f64 / play_res.0 as f64;
    let sy = frame.height() as f64 / play_res.1 as f64;
    let origin_x = (target.x as f64 * sx).round() as u32;
    let origin_y = (target.y as f64 * sy).round() as u32;
    let w = (target.width as f64 * sx).round().max(1.0) as usize;
    let h = (target.height as f64 * sy).round().max(1.0) as usize;
    if origin_x.saturating_add(w as u32) > frame.width()
        || origin_y.saturating_add(h as u32) > frame.height()
    {
        return None;
    }
    if w < 2 || h < 2 {
        return None;
    }
    let mut border = Vec::with_capacity((w + h) * 2);
    let gray = |x: usize, y: usize| {
        let p = frame.get_pixel(origin_x + x as u32, origin_y + y as u32).0;
        (p[0] as u16 * 30 + p[1] as u16 * 59 + p[2] as u16 * 11) / 100
    };
    for x in 0..w {
        border.push(gray(x, 0));
        border.push(gray(x, h - 1));
    }
    for y in 1..h - 1 {
        border.push(gray(0, y));
        border.push(gray(w - 1, y));
    }
    border.sort_unstable();
    let background = border[border.len() / 2] as i32;
    // Compare both masks at half coverage, independent of source contrast.
    let mut contrast = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            contrast.push((gray(x, y) as i32 - background).unsigned_abs() as u8);
        }
    }
    let peak = *contrast.iter().max()?;
    if peak < 32 {
        return None;
    }
    let mask = contrast
        .into_iter()
        .map(|v| v >= peak.div_ceil(2))
        .collect::<Vec<_>>();
    ink_features(&mask, w, h)
}

fn rendered_features(image: &image::RgbaImage) -> Option<InkFeatures> {
    let mask = image.pixels().map(|p| p.0[3] >= 128).collect::<Vec<_>>();
    ink_features(&mask, image.width() as usize, image.height() as usize)
}

fn visual_distance(a: InkFeatures, b: InkFeatures) -> f64 {
    (a.density - b.density).abs()
        + (a.edge_ratio - b.edge_ratio).abs() / a.edge_ratio.max(b.edge_ratio) * 0.2
        + (a.horizontal_ratio - b.horizontal_ratio).abs() * 0.2
        + (a.vertical_ratio - b.vertical_ratio).abs() * 0.2
}

/// Reuse a face only when it is approved and covers every new label.
pub(super) fn reference_variant(
    scene: &pipeline::Scene<'_>,
    args: &TypesettingArgs,
    members: &[GroupTarget],
    reference: &continuity::Reference,
) -> Result<Option<font_collect::FontVariant>> {
    let Some(name) = reference.family.as_deref() else {
        let style = &scene.doc.events[members[0].event_id - 1].style;
        if members.iter().any(|m| {
            !scene.doc.events[m.event_id - 1]
                .style
                .eq_ignore_ascii_case(style)
        }) {
            return Err(error(
                "Use one ASS style for references that inherit their font",
            ));
        }
        return Ok(None);
    };
    let candidates = args
        .font_candidates
        .as_deref()
        .ok_or_else(|| error("Supply approved font_candidates to verify the reference face"))?;
    let text = members
        .iter()
        .map(|m| uppercase_visible_text(&scene.doc.events[m.event_id - 1].raw_text))
        .collect::<Vec<_>>()
        .join(" ");
    let faces =
        font_collect::eligible_variants(candidates, scene.fonts.directory().as_deref(), &text)
            .map_err(error)?;
    let face = faces
        .into_iter()
        .find(|f| {
            f.ass_name.eq_ignore_ascii_case(name)
                && Some(f.bold) == reference.bold
                && f.weight >= 250
        })
        .ok_or_else(|| {
            error(format!(
                "Reference face {name} is unavailable, unapproved, or missing glyphs"
            ))
        })?;
    Ok(Some(face))
}

pub(super) fn choose_variant(
    scene: &pipeline::Scene<'_>,
    candidates: &[String],
    args: &TypesettingArgs,
    members: &[(usize, TargetRect)],
    frame: &image::RgbaImage,
) -> Result<font_collect::FontVariant> {
    let (doc, lines, fonts, size, sample_ms) = (
        scene.doc,
        scene.lines,
        scene.fonts,
        scene.size,
        scene.sample_ms,
    );
    let text = members
        .iter()
        .map(|(id, _)| uppercase_visible_text(&doc.events[id - 1].raw_text))
        .collect::<Vec<_>>()
        .join(" ");
    let allowed = font_collect::eligible_variants(candidates, fonts.directory().as_deref(), &text)
        .map_err(error)?;
    let samples: Vec<_> = members
        .iter()
        .filter_map(|(id, target)| {
            reference_features(frame, target, size).map(|features| (*id, target, features))
        })
        .collect();
    if samples.is_empty() {
        return Err(error("Cannot measure ink in the source region"));
    }
    let mut best: Option<(f64, font_collect::FontVariant)> = None;
    // Bound work if a family has many installed faces, while keeping a fair
    // shortlist for every approved family.
    let mut per_family = std::collections::HashMap::<String, usize>::new();

    for variant in allowed {
        let count = per_family.entry(variant.family.to_lowercase()).or_default();
        if *count >= 9 {
            continue;
        }
        *count += 1;

        let mut total = 0.0;
        let mut measured = 0;
        for &(id, target, source) in &samples {
            let (prefix, tag, suffix, _) = candidate(
                &doc.events[id - 1].raw_text,
                target,
                TypesettingMode::Create,
            )?;
            let playres_ink_height = source.ink_height * size.1 as f64 / frame.height() as f64;
            let font_size = ((playres_ink_height * 1.35).round() as u32)
                .max(args.min_font_size.unwrap_or(8))
                .min(args.max_font_size.unwrap_or(512))
                .clamp(1, 1024);
            let raw = format!("{prefix}{}{}{}{}", variant.tags(), tag, font_size, suffix);
            let rendered = fonts.render_verified(
                &isolated(doc, lines, id, &raw),
                sample_ms,
                size.0,
                size.1,
                &variant,
            )?;
            if let Some(features) = rendered.as_ref().and_then(rendered_features) {
                total += visual_distance(source, features);
                measured += 1;
            }
        }
        if measured != samples.len() {
            continue;
        }
        let distance = total / measured as f64;
        if best.as_ref().is_none_or(|(score, _)| distance < *score) {
            best = Some((distance, variant));
        }
    }
    best.map(|(_, variant)| variant)
        .ok_or_else(|| error("No approved font variant rendered visible text"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edge_ratio_is_normalized_by_ink_height() {
        let small = ink_features(&[true, false, true, false], 2, 2).unwrap();
        let large = ink_features(
            &[
                true, true, false, false, true, true, false, false, true, true, false, false, true,
                true, false, false,
            ],
            4,
            4,
        )
        .unwrap();
        assert!((small.edge_ratio - large.edge_ratio).abs() < f64::EPSILON);
    }
    #[test]
    fn ink_features_compare_shape_metrics_without_matching_glyphs() {
        let compact = ink_features(
            &[false, true, false, true, false, false, true, true, true],
            3,
            3,
        )
        .unwrap();
        let dense = ink_features(&[true; 9], 3, 3).unwrap();
        assert!(visual_distance(compact, compact) == 0.0);
        assert!(visual_distance(compact, dense) > 0.0);
        assert!(ink_features(&[false; 4], 2, 2).is_none());
    }
}

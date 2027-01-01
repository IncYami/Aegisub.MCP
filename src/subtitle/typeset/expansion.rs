use super::TargetRect;

fn edge_margin(size: (u32, u32)) -> (u32, u32) {
    let (w, h) = size;
    ((w / 24).max(2).min(w / 8), (h / 24).max(2).min(h / 8))
}

/// Measure clear horizontal runs in frame pixels. Report conservative PlayRes bounds.
pub(super) fn expand(
    frame: &image::RgbaImage,
    size: (u32, u32),
    masks: &[TargetRect],
    groups: &[Vec<usize>],
    padding: u32,
) -> Vec<TargetRect> {
    let (w, h) = frame.dimensions();
    if [w, h, size.0, size.1].contains(&0) {
        return masks.to_vec();
    }
    let sx = w as f64 / size.0 as f64;
    let sy = h as f64 / size.1 as f64;
    let mut areas = masks.to_vec();
    // Use a shared baseline only for a row with a substantial common band.
    for group in groups.iter().filter(|g| g.len() > 1) {
        let top = group.iter().map(|&i| masks[i].y).max().unwrap();
        let bottom = group
            .iter()
            .map(|&i| masks[i].y + masks[i].height)
            .min()
            .unwrap();
        let shortest = group.iter().map(|&i| masks[i].height).min().unwrap();
        if bottom.saturating_sub(top) * 4 >= shortest * 3 {
            for &i in group {
                areas[i].y = top;
                areas[i].height = bottom - top;
            }
        }
    }
    for (i, t) in areas.iter_mut().enumerate() {
        let left = (t.x as f64 * sx).floor() as u32;
        let right = (((t.x + t.width) as f64 * sx).ceil() as u32).min(w);
        let top = (t.y as f64 * sy).floor() as u32;
        let bottom = (((t.y + t.height) as f64 * sy).ceil() as u32).min(h);
        if left >= right || top >= bottom {
            continue;
        }
        let cx = t.x + t.width / 2;
        let mut radius = None;
        let mut lo = 0;
        let mut hi = size.0;
        for (j, other) in masks.iter().enumerate() {
            if i == j || other.y >= t.y + t.height || other.y + other.height <= t.y {
                continue;
            }
            let center = other.x + other.width / 2;
            let half = cx.abs_diff(center).saturating_sub(padding) / 2;
            radius = Some(radius.map_or(half, |r: u32| r.min(half)));
            if center < cx {
                lo = lo.max(other.x + other.width);
            } else {
                hi = hi.min(other.x);
            }
        }
        // Compare with the original edge, not a moving reference that can drift across a gradient.
        let clear = |x, edge| {
            (top..bottom).all(|y| {
                let a = frame.get_pixel(x, y).0;
                let b = frame.get_pixel(edge, y).0;
                a[3] == b[3] && a[..3].iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 32)
            })
        };
        let cap = radius.unwrap_or_else(|| t.width.min(t.height * 2));
        let start = ((lo.max(t.x.saturating_sub(cap)) as f64 * sx).ceil() as u32).min(left);
        let end = ((hi.min(t.x + t.width + cap) as f64 * sx).floor() as u32)
            .min(w)
            .max(right);
        let mut l = left;
        let mut r = right;
        while l > start && clear(l - 1, left) {
            l -= 1;
        }
        while r < end && clear(r, right - 1) {
            r += 1;
        }
        // Leave breathing room next to unrelated artwork. Never trim the mask.
        let clearance = ((padding.max(t.height / 4)) as f64 * sx).ceil() as u32;
        if l > start {
            l = (l + clearance).min(left);
        }
        if r < end {
            r = r.saturating_sub(clearance).max(right);
        }
        let l = ((l as f64 / sx).ceil() as u32).min(t.x);
        let r = ((r as f64 / sx).floor() as u32).max(t.x + t.width);
        let mut a = t.x - l;
        let mut b = r - (t.x + t.width);
        if let Some(radius) = radius {
            let extra = a.min(b).min(radius.saturating_sub(t.width.div_ceil(2)));
            a = extra;
            b = extra;
        } else if t.width > t.height * 8 {
            // Keep wide captions anchored to their source.
            a = a.min(b).min(t.height / 2);
            b = a;
        }
        t.x -= a;
        t.width += a + b;
    }
    areas
}
/// Rank nearby rectangles by detail and distance from the original lettering.
pub(super) fn complementary_targets(
    frame: &image::RgbaImage,
    size: (u32, u32),
    source: &TargetRect,
) -> Vec<TargetRect> {
    let (w, h) = size;
    if w < 32 || h < 24 || frame.width() == 0 || frame.height() == 0 {
        return vec![];
    }
    let (edge_x, edge_y) = edge_margin(size);
    let gap = (h / 100).max(3).min(w / 8);
    let regular_height = (source.height / 2).clamp((h / 30).max(14), (h / 18).max(18));
    let max_width = w - edge_x * 2;
    let width = (source.width + source.height.min(w / 10) * 2).clamp(w / 5, max_width);
    let cx = source.x + source.width / 2;
    // Trim the centered candidate when needed to preserve its source center.
    let centered_width = width
        .min(cx.saturating_sub(edge_x) * 2)
        .min((w - edge_x).saturating_sub(cx) * 2);
    let cy = source.y + source.height / 2;
    let top_margin = if source.y < h / 10 {
        (h / 50).max(2)
    } else {
        edge_y
    };
    let mut ranked = Vec::new();
    let mut consider = |x: u32, y: u32, width: u32, height: u32, cost: u32| {
        if width < 24
            || height < 14
            || x < edge_x
            || x.saturating_add(width) > w - edge_x
            || y < top_margin
            || y.saturating_add(height) > h - edge_y
        {
            return;
        }
        let area = TargetRect {
            x,
            y,
            width,
            height,
        };
        let (variance, edge) = detail(frame, size, &area);
        if variance <= 45 * 45 && edge <= 25 {
            ranked.push((cost + variance.isqrt() / 2 + edge, area));
        }
    };
    let above_height = regular_height.min(source.y.saturating_sub(gap + top_margin));
    for (y, height, cost) in [
        (source.y.saturating_sub(above_height + gap), above_height, 0),
        (source.y + source.height + gap, regular_height, 12),
    ] {
        // A narrower, offset box can avoid artwork just below one end of a label.
        for (span, penalty) in [(centered_width, 0), (width * 2 / 3, 4), (width / 3, 7)] {
            let x = if penalty == 0 {
                cx - span / 2
            } else {
                cx.saturating_sub(span / 2).clamp(edge_x, w - edge_x - span)
            };
            consider(x, y, span, height, cost + penalty);
            if penalty > 0 {
                let shift = (width / 5).min(source.width / 3);
                for shifted in [
                    x.saturating_sub(shift).max(edge_x),
                    (x + shift).min(w - edge_x - span),
                ] {
                    if shifted != x {
                        consider(shifted, y, span, height, cost + penalty + 3);
                    }
                }
            }
        }
    }
    let height = regular_height;
    let y = cy
        .saturating_sub(height / 2)
        .clamp(edge_y, h - edge_y - height);
    let right = source.x + source.width + gap;
    consider(
        right,
        y,
        width.min(w.saturating_sub(right + edge_x)),
        height,
        16,
    );
    let left = source.x.saturating_sub(gap);
    let span = width.min(left.saturating_sub(edge_x));
    consider(left - span, y, span, height, 16);
    ranked.sort_by_key(|(cost, _)| *cost);
    ranked.into_iter().map(|(_, area)| area).collect()
}

/// Find centered subtitle areas with a simple or horizontally banded background.
pub(super) fn adaptive_targets(
    frame: &image::RgbaImage,
    size: (u32, u32),
    source: &TargetRect,
) -> Vec<TargetRect> {
    let (w, h) = size;
    if w < 32 || h < 24 || frame.width() == 0 || frame.height() == 0 {
        return vec![];
    }
    let (edge_x, edge_y) = edge_margin(size);
    let gap = (h / 100).max(3).min(w / 8);
    let height = (source.height / 2).clamp((h / 30).max(14), (h / 18).max(18));
    let width = if source.height < h / 10 {
        (source.width + source.height.min(w / 10) * 2).clamp(w / 5, w - edge_x * 2)
    } else {
        (source.width * 9 / 10).clamp(w / 5, w - edge_x * 2)
    };
    let x = (source.x + source.width / 2)
        .saturating_sub(width / 2)
        .clamp(edge_x, w - edge_x - width);
    let mut result = Vec::new();
    let mut consider = |y: u32, edge: bool| {
        if y + height > h - edge_y || y < edge_y {
            return;
        }
        let area = TargetRect {
            x,
            y,
            width,
            height,
        };
        if overlaps(&area, source) {
            return;
        }
        let accepted = if edge {
            decorative_band(frame, size, &area)
        } else {
            // Broad strokes can have high variance without dense edges.
            let (_, edge_density) = detail(frame, size, &area);
            edge_density <= 50
        };
        if accepted && !result.contains(&area) {
            result.push(area);
        }
    };
    // Keep this order: below and above the source, then the stable frame edges.
    consider(
        source.y.saturating_add(source.height).saturating_add(gap),
        false,
    );
    consider(source.y.saturating_sub(height.saturating_add(gap)), false);
    consider(edge_y, true);
    consider(h.saturating_sub(height + edge_y), true);
    result
}

/// Keep the approved center when it remains near a valid area in the new shot.
pub(super) fn prefer_anchor(
    areas: &mut Vec<TargetRect>,
    position: (u32, u32),
    size: (u32, u32),
    frames: &[&image::RgbaImage],
) {
    let (x, y) = position;
    let (edge_x, edge_y) = edge_margin(size);
    for area in areas.iter() {
        let Some(left) = x.checked_sub(area.width / 2) else {
            continue;
        };
        let Some(top) = y.checked_sub(area.height / 2) else {
            continue;
        };
        if left.abs_diff(area.x) > area.width / 4
            || top.abs_diff(area.y) > area.height / 2
            || left < edge_x
            || top < edge_y
            || left.saturating_add(area.width) > size.0 - edge_x
            || top.saturating_add(area.height) > size.1 - edge_y
        {
            continue;
        }
        let shifted = TargetRect {
            x: left,
            y: top,
            ..area.clone()
        };
        if frames
            .iter()
            .all(|frame| detail(frame, size, &shifted).1 <= 50)
        {
            areas.insert(0, shifted);
            break;
        }
    }
}

fn overlaps(a: &TargetRect, b: &TargetRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

// Accept a clear horizontal strip at a frame edge, including pale and dark designs.
fn decorative_band(frame: &image::RgbaImage, size: (u32, u32), area: &TargetRect) -> bool {
    let mut row_luma = [0i32; 8];
    let mut row_spread = 0i32;
    for (j, value) in row_luma.iter_mut().enumerate() {
        let y = (area.y as u64 * 16 + (2 * j as u64 + 1) * area.height as u64)
            * frame.height() as u64
            / (16 * size.1 as u64);
        let mut samples = [0i32; 9];
        for (i, sample) in samples.iter_mut().enumerate() {
            let x = (area.x as u64 * 18 + (2 * i as u64 + 1) * area.width as u64)
                * frame.width() as u64
                / (18 * size.0 as u64);
            let [r, g, b, alpha] = frame.get_pixel(x as u32, y as u32).0;
            *sample = (3 * i32::from(r) + 6 * i32::from(g) + i32::from(b)) / 10;
            if alpha < 240 {
                return false;
            }
        }
        let lo = *samples.iter().min().unwrap();
        let hi = *samples.iter().max().unwrap();
        row_spread = row_spread.max(hi - lo);
        *value = samples.iter().sum::<i32>() / samples.len() as i32;
    }
    let vertical = row_luma
        .windows(2)
        .map(|pair| (pair[0] - pair[1]).abs())
        .max()
        .unwrap_or(0);
    row_spread <= 46 && vertical <= 48
}

// Sample a bounded grid in video coordinates. Reject busy areas before font fitting.
fn detail(frame: &image::RgbaImage, size: (u32, u32), area: &TargetRect) -> (u32, u32) {
    let mut sum = 0i64;
    let mut squares = 0i64;
    let mut edges = 0i64;
    let mut row = [0i64; 32];
    for j in 0..12 {
        let y = (area.y * 24 + (2 * j + 1) * area.height) as u64 * frame.height() as u64
            / (24 * size.1 as u64);
        let mut prev = 0;
        for (i, above) in row.iter_mut().enumerate() {
            let x = (area.x * 64 + (2 * i as u32 + 1) * area.width) as u64 * frame.width() as u64
                / (64 * size.0 as u64);
            let [r, g, b, _] = frame.get_pixel(x as u32, y as u32).0;
            let luma = (3 * i64::from(r) + 6 * i64::from(g) + i64::from(b)) / 10;
            sum += luma;
            squares += luma * luma;
            if i > 0 {
                edges += (luma - prev).abs();
            }
            if j > 0 {
                edges += (luma - *above).abs();
            }
            prev = luma;
            *above = luma;
        }
    }
    let n = 32 * 12;
    let variance = (squares * n - sum * sum) / (n * n);
    let edge = edges / (2 * n - 32 - 12);
    (variance as u32, edge as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn rect(x: u32, y: u32, width: u32, height: u32) -> TargetRect {
        TargetRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn adaptive_boxes_are_centered_and_ranked_by_location() {
        let frame = RgbaImage::from_pixel(1920, 1080, Rgba([210, 210, 210, 255]));
        let source = rect(175, 400, 584, 248);
        let got = adaptive_targets(&frame, (1920, 1080), &source);
        assert_eq!(got.len(), 4);
        assert_eq!(got[0].x + got[0].width / 2, 467);
        assert_eq!(got[0].width, 525);
        assert_eq!(got[0].y, source.y + source.height + 10);
        assert!(got[1].y + got[1].height + 10 <= source.y);
        assert_eq!(got[2].y, 45);
        assert_eq!(got[3].y + got[3].height, 1035);
    }

    #[test]
    fn adaptive_low_title_boxes_keep_the_complementary_width() {
        let frame = RgbaImage::from_pixel(1920, 1080, Rgba([210, 210, 210, 255]));
        for source in [rect(770, 200, 380, 67), rect(575, 200, 770, 72)] {
            let got = adaptive_targets(&frame, (1920, 1080), &source);
            assert_eq!(got[0].width, source.width + source.height * 2);
            assert_eq!(got[0].x + got[0].width / 2, 960);
        }
    }

    #[test]
    fn complementary_targets_try_the_space_above_before_below() {
        let frame = RgbaImage::from_pixel(320, 180, Rgba([235, 235, 235, 255]));
        let source = rect(100, 80, 100, 24);
        let targets = complementary_targets(&frame, (320, 180), &source);
        assert_eq!(
            targets.first().map(|r| r.y),
            Some(source.y - targets[0].height - 3)
        );
    }

    #[test]
    fn adaptive_rejects_noisy_edges_but_accepts_a_clear_decorative_band() {
        let mut frame = RgbaImage::from_pixel(640, 360, Rgba([200, 200, 200, 255]));
        for y in 0..360 {
            for x in 0..640 {
                let noise = ((x * 37 + y * 71 + x * y * 3) % 256) as u8;
                frame.put_pixel(x, y, Rgba([noise, noise, noise, 255]));
            }
        }
        assert!(adaptive_targets(&frame, (640, 360), &rect(250, 150, 140, 40)).is_empty());

        for y in 0..80 {
            let value = (100 + y * 2) as u8;
            for x in 0..640 {
                frame.put_pixel(x, y, Rgba([value, value, value, 255]));
            }
        }
        let got = adaptive_targets(&frame, (640, 360), &rect(250, 150, 140, 40));
        assert!(got.iter().any(|area| area.y == edge_margin((640, 360)).1));
    }

    #[test]
    fn nearby_boxes_follow_the_source_and_avoid_busy_artwork() {
        let mut frame = RgbaImage::from_pixel(640, 360, Rgba([240, 240, 240, 255]));
        let source = rect(38, 70, 60, 30);
        let boxes = complementary_targets(&frame, (320, 180), &source);
        assert_eq!(boxes[0].x + boxes[0].width / 2, 68);
        assert!(boxes[0].y + boxes[0].height <= source.y);
        for y in 90..139 {
            for x in 0..640 {
                let v = if y / 5 % 2 == 0 { 0 } else { 255 };
                frame.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        let boxes = complementary_targets(&frame, (320, 180), &source);
        assert!(boxes[0].y >= source.y + source.height);
        assert!(complementary_targets(&frame, (320, 180), &rect(0, 0, 320, 180)).is_empty());
    }

    #[test]
    fn short_labels_fit_beside_artwork_below_the_source() {
        let mut frame = RgbaImage::from_pixel(640, 360, Rgba([230, 230, 230, 255]));
        for y in 130..180 {
            for x in 152..300 {
                let v = if y / 4 % 2 == 0 { 0 } else { 255 };
                frame.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        let targets = complementary_targets(&frame, (640, 360), &rect(60, 50, 190, 80));
        assert!(
            targets
                .iter()
                .any(|area| area.y >= 130 && area.x + area.width <= 155)
        );
    }

    #[test]
    fn nearby_boxes_stay_inside_playres_at_the_corners() {
        let frame = RgbaImage::from_pixel(120, 90, Rgba([5, 5, 5, 255]));
        for source in [rect(0, 0, 80, 40), rect(240, 140, 80, 40)] {
            let boxes = complementary_targets(&frame, (320, 180), &source);
            assert!(!boxes.is_empty());
            for b in boxes {
                assert!(b.x + b.width <= 320 && b.y + b.height <= 180);
                assert!(b.x >= 13 && b.x + b.width <= 307);
                assert!(b.y >= 7 && b.y + b.height <= 173);
                assert!(
                    b.x + b.width <= source.x
                        || b.y + b.height <= source.y
                        || b.y >= source.y + source.height
                        || b.x >= source.x + source.width
                );
            }
        }
    }

    #[test]
    fn adaptive_and_complementary_targets_keep_a_resolution_scaled_edge_margin() {
        let frame = RgbaImage::from_pixel(1920, 1080, Rgba([205, 205, 205, 255]));
        let source = rect(20, 400, 400, 100);
        for area in adaptive_targets(&frame, (1920, 1080), &source)
            .into_iter()
            .chain(complementary_targets(&frame, (1920, 1080), &source))
        {
            assert!(area.x >= 80 && area.x + area.width <= 1840);
            assert!(area.y >= 45 && area.y + area.height <= 1035);
        }
    }

    #[test]
    fn expands_in_playres_units_when_frame_scale_differs() {
        let frame = RgbaImage::from_pixel(640, 360, Rgba([80, 80, 80, 255]));
        let got = expand(&frame, (320, 180), &[rect(100, 70, 20, 20)], &[], 0);
        assert_eq!(got[0].y, 70);
        assert_eq!(got[0].height, 20);
        assert!(got[0].width >= 55);
        assert_eq!(got[0].x + got[0].width / 2, 110);
    }

    #[test]
    fn stops_at_a_graphic_and_keeps_asymmetric_safe_space() {
        let mut frame = RgbaImage::from_pixel(320, 180, Rgba([80, 80, 80, 255]));
        for y in 65..95 {
            for x in 134..138 {
                frame.put_pixel(x, y, Rgba([220, 20, 20, 255]));
            }
        }
        let got = expand(&frame, (320, 180), &[rect(100, 70, 20, 20)], &[], 0);
        assert_eq!(got[0].x, 80);
        assert!(got[0].x + got[0].width <= 129);
    }

    #[test]
    fn paired_labels_stop_at_the_center_midpoint_with_padding() {
        let frame = RgbaImage::from_pixel(640, 360, Rgba([90, 90, 90, 255]));
        let masks = [rect(90, 70, 20, 20), rect(278, 70, 20, 20)];
        let got = expand(&frame, (400, 180), &masks, &[vec![0, 1]], 5);
        assert_eq!(got[0].x + got[0].width / 2, 100);
        assert_eq!(got[1].x + got[1].width / 2, 288);
        assert!(got[0].width >= 178);
        assert!(got[1].width >= 178);
        assert!(got[0].x + got[0].width + 5 <= got[1].x);
    }
}

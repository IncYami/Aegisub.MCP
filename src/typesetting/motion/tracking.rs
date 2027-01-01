use crate::subtitle::{Result, error};
#[cfg(test)]
use crate::typesetting::TargetRect;
use crate::typesetting::detection::Sign;

fn center(s: &Sign) -> (f64, f64) {
    (
        s.target.x as f64 + s.target.width as f64 / 2.0,
        s.target.y as f64 + s.target.height as f64 / 2.0,
    )
}

fn color(s: &str) -> Option<[u8; 3]> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    Some([
        u8::from_str_radix(&s[0..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..6], 16).ok()?,
    ])
}

fn color_distance(a: &str, b: &str) -> f64 {
    match (color(a), color(b)) {
        (Some(a), Some(b)) => {
            a.into_iter()
                .zip(b)
                .map(|(x, y)| f64::from(x.abs_diff(y)))
                .sum::<f64>()
                / 765.0
        }
        _ => 0.5,
    }
}

fn shape_distance(a: &Sign, b: &Sign) -> f64 {
    let aw = a.target.width.max(1) as f64;
    let ah = a.target.height.max(1) as f64;
    let bw = b.target.width.max(1) as f64;
    let bh = b.target.height.max(1) as f64;
    let scale = ((aw / bw).ln().abs() + (ah / bh).ln().abs()) * 0.5;
    let angle = (a.angle_clockwise_deg - b.angle_clockwise_deg)
        .abs()
        .min(180.0)
        / 45.0;
    (scale + angle).min(3.0) / 3.0
}

fn overlap(a: &Sign, b: &Sign) -> f64 {
    let (ax, ay, aw, ah) = (
        a.target.x as f64,
        a.target.y as f64,
        a.target.width as f64,
        a.target.height as f64,
    );
    let (bx, by, bw, bh) = (
        b.target.x as f64,
        b.target.y as f64,
        b.target.width as f64,
        b.target.height as f64,
    );
    let w = (ax + aw).min(bx + bw) - ax.max(bx);
    let h = (ay + ah).min(by + bh) - ay.max(by);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let intersection = w * h;
    intersection / (aw * ah + bw * bh - intersection).max(1.0)
}

/// Find a sign patch in another frame, tolerating a minority of cells hidden by
/// foreground motion. Coordinates and search radius are in the subtitle canvas.
/// The returned center uses that same coordinate system.
pub(super) fn match_patch(
    anchor_frame: &image::RgbaImage,
    frame: &image::RgbaImage,
    size: (u32, u32),
    anchor: &Sign,
    predicted: (f64, f64),
    search_radius: f64,
) -> Option<(f64, f64)> {
    if size.0 == 0
        || size.1 == 0
        || anchor_frame.width() == 0
        || frame.width() == 0
        || anchor_frame.height() == 0
        || frame.height() == 0
        || !predicted.0.is_finite()
        || !predicted.1.is_finite()
        || !search_radius.is_finite()
        || search_radius < 0.0
        || anchor.target.width < 16
        || anchor.target.height < 16
    {
        return None;
    }
    if anchor.target.x.saturating_add(anchor.target.width) > size.0
        || anchor.target.y.saturating_add(anchor.target.height) > size.1
    {
        return None;
    }
    let (sx, sy) = (
        anchor_frame.width() as f64 / size.0 as f64,
        anchor_frame.height() as f64 / size.1 as f64,
    );
    let (tx, ty) = (
        frame.width() as f64 / size.0 as f64,
        frame.height() as f64 / size.1 as f64,
    );
    let (acx, acy) = center(anchor);
    let (pw, ph) = (
        anchor.target.width as f64 * sx,
        anchor.target.height as f64 * sy,
    );
    let left = acx * sx - pw / 2.0;
    let top = acy * sy - ph / 2.0;
    if pw < 12.
        || ph < 12.
        || left < 0.0
        || top < 0.0
        || left + pw > anchor_frame.width() as f64
        || top + ph > anchor_frame.height() as f64
    {
        return None;
    }

    // Each cell is an independent vote. Sampling inside cells avoids relying on
    // the poster border, while trimming the worst votes permits partial occlusion.
    const COLS: usize = 8;
    const ROWS: usize = 6;
    let mut samples = vec![[[0u8; 3]; 9]; COLS * ROWS];
    let mut offsets = vec![(0.0f64, 0.0f64); COLS * ROWS * 9];
    for gy in 0..ROWS {
        for gx in 0..COLS {
            for oy in 0..3 {
                for ox in 0..3 {
                    let fx = (gx as f64 + (ox as f64 + 0.5) / 3.0) / COLS as f64;
                    let fy = (gy as f64 + (oy as f64 + 0.5) / 3.0) / ROWS as f64;
                    let x = ((acx - anchor.target.width as f64 / 2.0
                        + fx * anchor.target.width as f64)
                        * sx)
                        .floor()
                        .clamp(0.0, anchor_frame.width().saturating_sub(1) as f64)
                        as u32;
                    let y = ((acy - anchor.target.height as f64 / 2.0
                        + fy * anchor.target.height as f64)
                        * sy)
                        .floor()
                        .clamp(0.0, anchor_frame.height().saturating_sub(1) as f64)
                        as u32;
                    let p = anchor_frame.get_pixel(x, y);
                    let cell = gy * COLS + gx;
                    let sample = oy * 3 + ox;
                    samples[cell][sample] = [p[0], p[1], p[2]];
                    offsets[cell * 9 + sample] = (fx, fy);
                }
            }
        }
    }
    let cells: Vec<_> = samples
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| {
            let luma = |pixel: &[u8; 3]| {
                (3 * u16::from(pixel[0]) + 6 * u16::from(pixel[1]) + u16::from(pixel[2])) / 10
            };
            let (low, high) = cell.iter().map(luma).fold((255, 0), |(low, high), value| {
                (low.min(value), high.max(value))
            });
            (high - low >= 14).then_some(index)
        })
        .collect();
    if cells.len() < 8 {
        return None;
    }
    let target_w = anchor.target.width as f64 * tx;
    let target_h = anchor.target.height as f64 * ty;
    let score_at = |x: f64, y: f64| {
        let cx = x * tx;
        let cy = y * ty;
        let mut errors = [0.0f64; COLS * ROWS];
        for (index, &cell) in cells.iter().enumerate() {
            let mut cell_error = 0.0;
            for sample in 0..9 {
                let (fx, fy) = offsets[cell * 9 + sample];
                let px = (cx - target_w / 2.0 + fx * target_w).floor();
                let py = (cy - target_h / 2.0 + fy * target_h).floor();
                if px < 0.0 || py < 0.0 || px >= frame.width() as f64 || py >= frame.height() as f64
                {
                    cell_error += 1.0;
                } else {
                    let p = frame.get_pixel(px as u32, py as u32);
                    let a = samples[cell][sample];
                    cell_error += (0..3).map(|c| a[c].abs_diff(p[c]) as f64).sum::<f64>() / 765.0;
                }
            }
            errors[index] = cell_error / 9.0;
        }
        errors[..cells.len()].sort_by(f64::total_cmp);
        let kept = cells.len() * 2 / 3;
        errors[..kept].iter().sum::<f64>() / kept as f64
    };
    let step = (search_radius / 22.0).max(6.0);
    let n = (search_radius / step).ceil() as i32;
    let mut coarse = Vec::new();
    for iy in -n..=n {
        for ix in -n..=n {
            let dx = (ix as f64 * step).clamp(-search_radius, search_radius);
            let dy = (iy as f64 * step).clamp(-search_radius, search_radius);
            if dx.hypot(dy) <= search_radius {
                let x = predicted.0 + dx;
                let y = predicted.1 + dy;
                coarse.push((score_at(x, y), x, y));
            }
        }
    }
    coarse.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut seeds: Vec<(f64, f64)> = Vec::new();
    let separation = anchor.target.width.min(anchor.target.height) as f64 * 0.25;
    for &(_, x, y) in &coarse {
        if seeds
            .iter()
            .all(|&(sx, sy)| (x - sx).hypot(y - sy) > separation)
        {
            seeds.push((x, y));
            if seeds.len() == 5 {
                break;
            }
        }
    }
    if seeds.is_empty() {
        return None;
    }
    let fine_step = if search_radius < 2.0 {
        search_radius.max(0.5)
    } else {
        2.0
    };
    let mut fine = Vec::new();
    for (seed_x, seed_y) in seeds {
        let reach = step;
        let count = (reach / fine_step).ceil() as i32;
        for iy in -count..=count {
            for ix in -count..=count {
                let x = seed_x + ix as f64 * fine_step;
                let y = seed_y + iy as f64 * fine_step;
                let dx = x - predicted.0;
                let dy = y - predicted.1;
                if dx.hypot(dy) <= search_radius {
                    fine.push((score_at(x, y), x, y));
                }
            }
        }
    }
    fine.sort_by(|a, b| a.0.total_cmp(&b.0));
    let &(score, x, y) = fine.first()?;
    let runner = fine
        .iter()
        .skip(1)
        .find(|(_, ox, oy)| (x - ox).hypot(y - oy) > separation)
        .map_or(f64::INFINITY, |v| v.0);
    (score <= 0.14 && runner - score >= (score * 0.25).max(0.005)).then_some((x, y))
}

pub(super) fn match_sign(
    previous: &Sign,
    candidates: &[Sign],
    predicted: (f64, f64),
) -> Result<usize> {
    if candidates.is_empty() {
        return Err(error("No sign candidates to match"));
    }
    if !predicted.0.is_finite() || !predicted.1.is_finite() {
        return Err(error("Predicted sign center must be finite"));
    }
    let (px, py) = predicted;
    let scale = (previous.target.width.max(previous.target.height).max(1) as f64).max(24.0);
    let mut scored: Vec<(usize, f64)> = candidates
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let (x, y) = center(s);
            (x - px).hypot(y - py) <= scale.max(40.)
                && s.score >= 0.65
                && s.contrast >= 1.5
                && color_distance(&previous.foreground_rgb, &s.foreground_rgb) <= 0.30
                && s.target.width > 0
                && s.target.height > 0
                && s.score.is_finite()
                && s.contrast.is_finite()
                && s.angle_clockwise_deg.is_finite()
        })
        .map(|(i, s)| {
            let (x, y) = center(s);
            let distance =
                (((x - px).powi(2) + (y - py).powi(2)).sqrt() / (scale * 3.0)).min(2.0) / 2.0;
            let shape = shape_distance(previous, s);
            let colors = (color_distance(&previous.foreground_rgb, &s.foreground_rgb)
                + color_distance(&previous.background_rgb, &s.background_rgb))
                * 0.5;
            let visual = 0.8 * shape + 0.2 * (1.0 - overlap(previous, s));
            let confidence = (1.0 - s.score.clamp(0.0, 1.0)) * 0.12
                + (1.0 - s.contrast.clamp(0.0, 20.0) / 20.0) * 0.08;
            (
                i,
                distance * 0.48 + visual * 0.27 + colors * 0.20 + confidence,
            )
        })
        .collect();
    scored.sort_by(|a, b| a.1.total_cmp(&b.1));
    let Some(&(index, best)) = scored.first() else {
        return Err(error("No valid sign candidates to match"));
    };
    let next = scored.get(1).map_or(f64::INFINITY, |v| v.1);
    if best > 0.62 || next - best < 0.055 {
        return Err(error("Sign match is weak or ambiguous"));
    }
    Ok(index)
}

pub(super) fn scene_cut(a: &image::RgbaImage, b: &image::RgbaImage) -> bool {
    if a.width() == 0 || a.height() == 0 || b.width() == 0 || b.height() == 0 {
        return true;
    }
    const COLS: u32 = 24;
    const ROWS: u32 = 14;
    let mut changed = 0;
    let mut total = 0.0;
    for gy in 0..ROWS {
        for gx in 0..COLS {
            let x1 = ((2 * gx + 1) as u64 * a.width() as u64 / (2 * COLS as u64)) as u32;
            let y1 = ((2 * gy + 1) as u64 * a.height() as u64 / (2 * ROWS as u64)) as u32;
            let x2 = ((2 * gx + 1) as u64 * b.width() as u64 / (2 * COLS as u64)) as u32;
            let y2 = ((2 * gy + 1) as u64 * b.height() as u64 / (2 * ROWS as u64)) as u32;
            let p = a.get_pixel(x1.min(a.width() - 1), y1.min(a.height() - 1));
            let q = b.get_pixel(x2.min(b.width() - 1), y2.min(b.height() - 1));
            let d = (0..3).map(|c| p[c].abs_diff(q[c]) as f64).sum::<f64>() / 3.0;
            total += d;
            changed += u32::from(d > 48.0);
        }
    }
    let mean = total / f64::from(COLS * ROWS);
    changed as f64 / f64::from(COLS * ROWS) > 0.46 && mean > 54.0
}

#[cfg(test)]
mod tests {

    use super::*;

    fn sign(id: usize, x: u32, y: u32, w: u32, h: u32) -> Sign {
        Sign {
            id,
            target: TargetRect {
                x,
                y,
                width: w,
                height: h,
            },
            angle_clockwise_deg: 0.0,
            score: 0.9,
            foreground_rgb: "#FFFFFF".into(),
            background_rgb: "#101010".into(),
            contrast: 12.0,
            ass_tags: String::new(),
        }
    }

    #[test]
    fn tracks_predicted_sign_among_distractors() {
        let prior = sign(0, 40, 40, 120, 32);
        let candidates = [sign(1, 42, 41, 119, 32), sign(2, 350, 180, 120, 32)];
        assert_eq!(match_sign(&prior, &candidates, (101.0, 57.0)).unwrap(), 0);
    }

    #[test]
    fn rejects_ambiguous_matches() {
        let prior = sign(0, 40, 40, 120, 32);
        let candidates = [sign(1, 41, 40, 120, 32), sign(2, 41, 40, 120, 32)];
        assert!(match_sign(&prior, &candidates, (101.0, 56.0)).is_err());
    }

    #[test]
    fn rejects_unrelated_regions_even_when_alone() {
        let previous = sign(1, 40, 50, 120, 32);
        let mut other = sign(2, 400, 250, 120, 32);
        assert!(match_sign(&previous, &[other.clone()], (100., 66.)).is_err());
        other.target = previous.target.clone();
        other.foreground_rgb = "#000000".into();
        assert!(match_sign(&previous, &[other], (100., 66.)).is_err());
    }

    #[test]
    fn scene_cut_uses_coarse_frame_change() {
        let dark = image::RgbaImage::from_pixel(96, 54, image::Rgba([0, 0, 0, 255]));
        let bright = image::RgbaImage::from_pixel(96, 54, image::Rgba([255, 255, 255, 255]));
        assert!(!scene_cut(&dark, &dark));
        assert!(scene_cut(&dark, &bright));
    }

    #[test]
    fn patch_match_tracks_occluded_unique_texture() {
        use image::{Rgba, RgbaImage};
        let mut anchor_frame = RgbaImage::from_pixel(240, 140, Rgba([20, 25, 30, 255]));
        let mut frame = RgbaImage::from_pixel(240, 140, Rgba([20, 25, 30, 255]));
        for y in 35..95 {
            for x in 35..115 {
                // Use uneven strokes that remain recognizable at the coarse search step.
                let (u, v) = ((x - 35) / 7, (y - 35) / 6);
                let c = (((u * 19 + v * 31 + (u * v) % 47) % 220) + 25) as u8;
                anchor_frame.put_pixel(x, y, Rgba([c, c.wrapping_mul(3), c.wrapping_mul(7), 255]));
            }
        }
        for y in 39..99 {
            for x in 103..183 {
                let ax = x - 68;
                let ay = y - 4;
                let p = *anchor_frame.get_pixel(ax, ay);
                frame.put_pixel(x, y, p);
            }
        }
        // Hide about one quarter of the target cells with a moving foreground object.
        for y in 39..65 {
            for x in 103..135 {
                frame.put_pixel(x, y, Rgba([245, 40, 20, 255]));
            }
        }
        let anchor = sign(0, 35, 35, 80, 60);
        let found =
            match_patch(&anchor_frame, &frame, (240, 140), &anchor, (140., 69.), 35.).unwrap();
        assert!(
            (found.0 - 143.).abs() <= 2.0 && (found.1 - 69.).abs() <= 2.0,
            "{found:?}"
        );
    }
}

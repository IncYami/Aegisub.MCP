use super::{Result, detection::Sign, error};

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
    use super::super::typeset::TargetRect;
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
}

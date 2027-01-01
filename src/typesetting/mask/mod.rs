//! Conservative background color measurement for a known subtitle region.

use crate::typesetting::TargetRect;
mod adaptive;
pub(super) mod plan;
mod surface;
use image::RgbaImage;

const COLOR_TOLERANCE: u8 = 14;
const MIN_RING_MATCH: f64 = 0.90;
const MIN_INTERIOR_MATCH: f64 = 0.29;

/// Return a uniform RGB background color around and inside a PlayRes rectangle.
///
/// The outer ring establishes the candidate color. The interior may contain
/// sparse contrasting text, but must still agree strongly with that color.
pub(super) fn measure(
    image: &RgbaImage,
    target: &TargetRect,
    size: (u32, u32),
) -> std::result::Result<[u8; 3], &'static str> {
    measure_with_ring(image, target, size, 3)
}

pub(super) fn verify_fit(
    image: &RgbaImage,
    target: &TargetRect,
    size: (u32, u32),
) -> std::result::Result<[u8; 3], &'static str> {
    measure_with_ring(image, target, size, 1)
}

fn measure_with_ring(
    image: &RgbaImage,
    target: &TargetRect,
    size: (u32, u32),
    pad: i64,
) -> std::result::Result<[u8; 3], &'static str> {
    if size.0 == 0 || size.1 == 0 || image.width() == 0 || image.height() == 0 {
        return Err("invalid image or PlayRes size");
    }
    if target.width == 0 || target.height == 0 {
        return Err("target rectangle is empty");
    }

    let sx = image.width() as f64 / size.0 as f64;
    let sy = image.height() as f64 / size.1 as f64;
    let left = (target.x as f64 * sx).floor() as i64;
    let top = (target.y as f64 * sy).floor() as i64;
    let right = ((target.x + target.width) as f64 * sx).ceil() as i64;
    let bottom = ((target.y + target.height) as f64 * sy).ceil() as i64;
    if left < 0 || top < 0 || right > image.width() as i64 || bottom > image.height() as i64 {
        return Err("target rectangle is outside the image");
    }
    let (l, t, r, b) = (left as u32, top as u32, right as u32, bottom as u32);
    if r <= l || b <= t {
        return Err("target rectangle is empty");
    }

    if left < pad
        || top < pad
        || right + pad > image.width() as i64
        || bottom + pad > image.height() as i64
    {
        return Err("not enough image margin around target");
    }

    let mut ring = Vec::new();
    let (el, et, er, eb) = (
        (left - pad) as u32,
        (top - pad) as u32,
        (right + pad) as u32,
        (bottom + pad) as u32,
    );
    for y in et..eb {
        for x in el..er {
            if x < l || x >= r || y < t || y >= b {
                ring.push(rgb(image, x, y));
            }
        }
    }
    let background = dominant(&ring).ok_or("no background color found")?;
    // A narrow ring can contain antialiasing at the edge of a nearby rule.
    let tolerance = if pad == 1 { 28 } else { COLOR_TOLERANCE };
    let ring_match = ring
        .iter()
        .filter(|p| {
            p.iter()
                .zip(background)
                .all(|(a, b)| a.abs_diff(b) <= tolerance)
        })
        .count();
    if ring_match as f64 / (ring.len() as f64) < MIN_RING_MATCH {
        return Err("background around target is not uniform");
    }

    // Blur and nearby rows can darken the top and bottom of the ring.
    // Prefer clean side samples only if they agree with the immediate border.
    let sides: Vec<_> = (t..b)
        .flat_map(|y| {
            (l.saturating_sub(10)..l)
                .chain(r..(r + 10).min(image.width()))
                .map(move |x| rgb(image, x, y))
        })
        .filter(|&p| near(p, background))
        .collect();
    let background = dominant(&sides)
        .filter(|c| c.iter().zip(background).all(|(a, b)| a.abs_diff(b) <= 8))
        .unwrap_or(background);
    let mut ink = 0;
    let mut clear = 0;
    let (mut first_ink, mut last_ink) = (r, l);
    let mut columns = vec![0u32; (r - l) as usize];
    for y in t..b {
        let mut run = 0;
        for x in l..r {
            let p = rgb(image, x, y);
            if near(p, background) {
                clear += 1;
            }
            let col = &mut columns[(x - l) as usize];
            if p.iter().zip(background).any(|(a, b)| a.abs_diff(b) > 42) {
                if x == l || x + 1 == r || y == t || y + 1 == b {
                    return Err("Ink crosses the mask edge.");
                }
                first_ink = first_ink.min(x);
                last_ink = last_ink.max(x);
                ink += 1;
                run += 1;
                *col += 1;
                // Tight crops can contain full-height glyph stems. Keep the edge
                // check above and reject isolated vertical lines below.
                if run * 10 >= (r - l) * 8 || (pad > 1 && *col * 10 >= (b - t) * 9) {
                    return Err("A long stroke crosses the target.");
                }
            } else {
                run = 0;
                *col = 0;
            }
        }
    }
    if pad == 1 && last_ink.saturating_sub(first_ink) + 1 < ((b - t) / 2).max(4) {
        return Err("Check the isolated stroke.");
    }
    let area = (r - l) * (b - t);
    if ink < 6 || (clear as f64) / (area as f64) < MIN_INTERIOR_MATCH {
        return Err("Check the lettering and background coverage.");
    }
    Ok(background)
}

/// Fit a proposed region to its text ink. Long horizontal rules are ignored.
/// A clearly separated leading code is dropped when a second text group follows.
pub(super) fn fit(
    image: &RgbaImage,
    target: &TargetRect,
    size: (u32, u32),
) -> std::result::Result<(TargetRect, [u8; 3]), &'static str> {
    // Refinement must also run when the original rectangle contains a rule or
    // touches a text edge. The fitted rectangle receives the strict validation.
    if let Ok(color) = measure(image, target, size) {
        return Ok((target.clone(), color));
    }
    let color = ring_color(image, target, size)?;
    let sx = image.width() as f64 / size.0 as f64;
    let sy = image.height() as f64 / size.1 as f64;
    let l = (target.x as f64 * sx).floor() as u32;
    let t = (target.y as f64 * sy).floor() as u32;
    let r = ((target.x + target.width) as f64 * sx).ceil() as u32;
    let b = ((target.y + target.height) as f64 * sy).ceil() as u32;
    let w = (r - l) as usize;
    let h = (b - t) as usize;
    let mut rows = vec![0usize; h];
    let mut soft_rows = vec![0usize; h];
    let mut cols = vec![0usize; w];
    let mut ink = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = rgb(image, l + x as u32, t + y as u32);
            if p.iter().zip(color).any(|(a, z)| a.abs_diff(z) > 28) {
                soft_rows[y] += 1;
            }
            if p.iter().zip(color).any(|(a, z)| a.abs_diff(z) > 42) {
                ink[y * w + x] = true;
                rows[y] += 1;
            }
        }
    }
    // Remove thin rules that span most of the candidate. Recompute the
    // horizontal profile after clearing them so they cannot join text groups.
    let row_limit = (w * 3 / 5).max(8);
    let mut rule_present = false;
    let (mut top_limit, mut bottom_limit) = (0, h);
    for y in 0..h {
        if (soft_rows[y] * 10 >= w * 9 && (y < h / 4 || y >= h - h / 4))
            || rows[y] >= row_limit
                && ink[y * w..(y + 1) * w]
                    .split(|p| !*p)
                    .any(|run| run.len() >= row_limit)
        {
            if y >= h / 4 && y < h - h / 4 {
                return Err("A rule divides the lettering.");
            }
            rule_present = true;
            if y < h / 4 {
                top_limit = y + 1;
            } else {
                bottom_limit = bottom_limit.min(y);
            }
            for x in 0..w {
                ink[y * w + x] = false;
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            if ink[y * w + x] {
                cols[x] += 1;
            }
        }
    }
    let mut active = Vec::new();
    for (x, count) in cols.iter().enumerate() {
        if *count >= 1 {
            active.push(x);
        }
    }
    if active.len() < 4 {
        return Err("No compact text remains after excluding long strokes.");
    }
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut start = active[0];
    let mut end = start;
    for &x in active.iter().skip(1) {
        if x - end > (h / 2).max(8) {
            groups.push((start, end));
            start = x;
        }
        end = x;
    }
    groups.push((start, end));
    // Split only when the gap is large relative to text height and both sides
    // contain meaningful ink. The right group is usually the title after a code.
    let (mut x0, mut x1) = (active[0], *active.last().unwrap());
    if groups.len() == 2 {
        let left_ink: usize = (groups[0].0..=groups[0].1).map(|x| cols[x]).sum();
        let right_ink: usize = (groups[1].0..=groups[1].1).map(|x| cols[x]).sum();
        let gap = groups[1].0 - groups[0].1 - 1;
        if rule_present && gap >= (h / 2).max(10) && left_ink >= 8 && right_ink >= 8 {
            x0 = groups[1].0;
            x1 = groups[1].1;
        }
    }
    let (mut y0, mut y1) = (h, 0usize);
    for y in 0..h {
        if (x0..=x1).any(|x| ink[y * w + x]) {
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    if y0 > y1 {
        return Err("No compact text remains after excluding long strokes.");
    }
    // Add a small antialiasing margin, then convert back to PlayRes units.
    let pad_x = ((h as f64 * 0.12).round() as usize).clamp(1, 5);
    let pad_y = 2usize;
    let x0 = x0.saturating_sub(pad_x);
    let x1 = (x1 + pad_x + 1).min(w);
    let y0 = y0
        .saturating_sub(pad_y)
        .max(top_limit + usize::from(top_limit > 0));
    let y1 = (y1 + pad_y + 1).min(bottom_limit - usize::from(bottom_limit < h));
    if y0 >= y1 {
        return Err("No clear margin beside the rule.");
    }
    let px = |v: u32, scale: f64, floor: bool| -> u32 {
        let q = v as f64 / scale;
        if floor {
            q.floor() as u32
        } else {
            q.ceil() as u32
        }
    };
    let left = px(l + x0 as u32, sx, true);
    let top = px(t + y0 as u32, sy, true);
    let right = px(l + x1 as u32, sx, false);
    let bottom = px(t + y1 as u32, sy, false);
    let fitted = TargetRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    };
    verify_fit(image, &fitted, size).map(|c| (fitted, c))
}

fn ring_color(
    image: &RgbaImage,
    target: &TargetRect,
    size: (u32, u32),
) -> std::result::Result<[u8; 3], &'static str> {
    if size.0 == 0 || size.1 == 0 || target.width == 0 || target.height == 0 {
        return Err("invalid image or PlayRes size");
    }
    let sx = image.width() as f64 / size.0 as f64;
    let sy = image.height() as f64 / size.1 as f64;
    let l = (target.x as f64 * sx).floor() as i64;
    let t = (target.y as f64 * sy).floor() as i64;
    let r = ((target.x + target.width) as f64 * sx).ceil() as i64;
    let b = ((target.y + target.height) as f64 * sy).ceil() as i64;
    if l < 3 || t < 3 || r + 3 > image.width() as i64 || b + 3 > image.height() as i64 {
        return Err("not enough image margin around target");
    }
    let mut ring = Vec::new();
    for y in t - 3..b + 3 {
        for x in l - 3..r + 3 {
            if x < l || x >= r || y < t || y >= b {
                ring.push(rgb(image, x as u32, y as u32));
            }
        }
    }
    dominant(&ring).ok_or("no background color found")
}

fn rgb(image: &RgbaImage, x: u32, y: u32) -> [u8; 3] {
    let p = image.get_pixel(x, y).0;
    [p[0], p[1], p[2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(&x, y)| x.abs_diff(y) <= COLOR_TOLERANCE)
}

fn dominant(pixels: &[[u8; 3]]) -> Option<[u8; 3]> {
    if pixels.is_empty() {
        return None;
    }
    Some(std::array::from_fn(|i| {
        let mut channel: Vec<_> = pixels.iter().map(|p| p[i]).collect();
        *channel.select_nth_unstable(pixels.len() / 2).1
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> TargetRect {
        TargetRect {
            x: 308,
            y: 812,
            width: 110,
            height: 42,
        }
    }

    fn frame() -> RgbaImage {
        RgbaImage::from_pixel(1920, 1080, image::Rgba([253, 251, 253, 255]))
    }

    #[test]
    fn measures_light_background_with_sparse_japanese_text_and_small_blur() {
        let mut image = frame();
        // Simulate a dark glyph body and a small antialiased fringe.
        for y in 823..842 {
            for x in 330..396 {
                if (x + y) % 3 != 0 {
                    image.put_pixel(x, y, image::Rgba([67, 67, 67, 255]));
                } else {
                    image.put_pixel(x, y, image::Rgba([207, 205, 207, 255]));
                }
            }
        }
        assert_eq!(
            measure(&image, &target(), (1920, 1080)),
            Ok([253, 251, 253])
        );
    }

    #[test]
    fn rejects_blank_and_handles_dark_scaled_backgrounds() {
        let mut image = image::RgbaImage::from_pixel(160, 90, image::Rgba([16, 24, 32, 255]));
        let rect = TargetRect {
            x: 40,
            y: 40,
            width: 120,
            height: 60,
        };
        assert!(measure(&image, &rect, (320, 180)).is_err());
        for x in 36..39 {
            for y in 28..44 {
                image.put_pixel(x, y, image::Rgba([235, 235, 235, 255]));
            }
        }
        assert_eq!(measure(&image, &rect, (320, 180)), Ok([16, 24, 32]));
    }

    #[test]
    fn side_samples_compensate_for_a_soft_shadow_above_and_below_the_ink() {
        let mut image = frame();
        for y in (809..812).chain(854..857) {
            for x in 305..421 {
                image.put_pixel(x, y, image::Rgba([247, 245, 247, 255]));
            }
        }
        for y in 820..840 {
            image.put_pixel(340, y, image::Rgba([0, 0, 0, 255]));
        }
        assert_eq!(
            measure(&image, &target(), (1920, 1080)),
            Ok([253, 251, 253])
        );
    }

    #[test]
    fn refuses_multicolored_background() {
        let mut image = frame();
        for y in 809..860 {
            for x in 305..421 {
                if (x / 8 + y / 7) % 2 == 0 {
                    image.put_pixel(x, y, image::Rgba([90, 140, 190, 255]));
                }
            }
        }
        assert!(measure(&image, &target(), (1920, 1080)).is_err());
        assert!(fit(&image, &target(), (1920, 1080)).is_err());
    }

    #[test]
    fn refuses_a_rule_crossing_the_target_edge() {
        let mut image = frame();
        for x in 300..430 {
            image.put_pixel(x, 834, image::Rgba([30, 30, 30, 255]));
        }
        assert!(measure(&image, &target(), (1920, 1080)).is_err());
        assert!(fit(&image, &target(), (1920, 1080)).is_err());
    }

    #[test]
    fn fits_title_past_code_and_ignores_a_thin_rule() {
        let mut image = RgbaImage::from_pixel(1920, 1080, image::Rgba([253, 251, 253, 255]));
        // Two dark text groups with a clear gap. The long thin stroke is a rule.
        for (x0, x1) in [(120, 330), (370, 544)] {
            for y in 921..953 {
                for x in x0..x1 {
                    if (x + y) % 4 < 2 {
                        image.put_pixel(x, y, image::Rgba([45, 45, 45, 255]));
                    }
                }
            }
        }
        for x in 110..550 {
            for y in 959..963 {
                image.put_pixel(x, y, image::Rgba([45, 45, 45, 255]));
            }
        }
        let source = TargetRect {
            x: 110,
            y: 914,
            width: 440,
            height: 50,
        };
        let (fitted, color) = fit(&image, &source, (1920, 1080)).unwrap();
        assert!(fitted.x > 350, "{fitted:?}");
        assert!(
            fitted.y > 914 && fitted.y + fitted.height < 959,
            "{fitted:?}"
        );
        assert_eq!(color, [253, 251, 253]);
    }

    #[test]
    fn accepts_tall_stems_beside_a_soft_rule() {
        let mut image = frame();
        for x in 300..430 {
            for (y, value) in [(812, 110), (813, 170), (814, 211), (815, 234)] {
                image.put_pixel(x, y, image::Rgba([value, value, value, 255]));
            }
        }
        for x in (315..411).step_by(8) {
            for y in 817..851 {
                image.put_pixel(x, y, image::Rgba([35, 35, 35, 255]));
            }
        }
        let (bounds, _) = fit(&image, &target(), (1920, 1080)).unwrap();
        assert!(bounds.y > 814 && bounds.y < 817 && bounds.y + bounds.height > 850);
    }

    #[test]
    fn keeps_detached_text_groups_when_no_rule_identifies_a_code() {
        let mut image = frame();
        for (x0, x1) in [(330, 345), (380, 395)] {
            for y in 820..840 {
                for x in x0..x1 {
                    image.put_pixel(x, y, image::Rgba([45, 45, 45, 255]));
                }
            }
        }
        let source = TargetRect {
            x: 308,
            y: 812,
            width: 110,
            height: 42,
        };
        let (fitted, _) = fit(&image, &source, (1920, 1080)).unwrap();
        assert!(
            fitted.x < 350 && fitted.x + fitted.width > 380,
            "{fitted:?}"
        );
    }
}

//! Static ASS masks that preserve the background between strokes.
use super::{
    mask_surface::{self, Surface},
    typeset::TargetRect,
};
use image::RgbaImage;
use std::collections::BTreeMap;

pub(super) struct Plan {
    pub surface: Surface,
    pub raw_text: String,
    pub overlays: Vec<String>,
    pub kind: &'static str,
}

fn color(s: &Surface, x: f32, y: f32) -> [u8; 3] {
    std::array::from_fn(|c| {
        (s.center[c] as f32 + s.dx[c] * x + s.dy[c] * y)
            .round()
            .clamp(0., 255.) as u8
    })
}

fn range(s: &Surface) -> f32 {
    (0..3)
        .map(|i| s.dx[i].abs() + s.dy[i].abs())
        .fold(0., f32::max)
}

pub(super) fn candidate(frame: &RgbaImage, r: &TargetRect, size: (u32, u32)) -> Option<Surface> {
    let s = mask_surface::estimate(frame, r, size)?;
    (range(&s) >= 4. || s.noise >= 1.8).then_some(s)
}

// Validate strokes against the local plane. Reject text that crosses an edge,
// long rules, and regions without enough exposed background.
fn tiles(
    frame: &RgbaImage,
    r: &TargetRect,
    size: (u32, u32),
    s: &Surface,
    step: u32,
) -> Option<Vec<bool>> {
    let (w, h) = frame.dimensions();
    let (l, t) = (r.x * w / size.0, r.y * h / size.1);
    let (right, bottom) = (
        ((r.x + r.width) * w).div_ceil(size.0),
        ((r.y + r.height) * h).div_ceil(size.1),
    );
    let (nx, ny) = (r.width.div_ceil(step), r.height.div_ceil(step));
    if nx * ny > 65536 || right <= l + 3 || bottom <= t + 3 {
        return None;
    }
    let mut map = vec![false; (nx * ny) as usize];
    let mut columns = vec![0u32; (right - l) as usize];
    let (mut ink, mut clear) = (0, 0);
    let cutoff = (s.noise * 3.5).clamp(20., 40.) as u8;
    for y in t..bottom {
        let mut run = 0;
        for x in l..right {
            let fx = (x as f32 + 0.5) * size.0 as f32 / w as f32 - r.x as f32;
            let fy = (y as f32 + 0.5) * size.1 as f32 / h as f32 - r.y as f32;
            let bg = color(s, fx / r.width as f32 - 0.5, fy / r.height as f32 - 0.5);
            let diff = frame
                .get_pixel(x, y)
                .0
                .into_iter()
                .zip(bg)
                .map(|(a, b)| a.abs_diff(b))
                .max()?;
            let col = &mut columns[(x - l) as usize];
            if diff > 42 {
                if x == l || x + 1 == right || y == t || y + 1 == bottom {
                    return None;
                }
                ink += 1;
                run += 1;
                *col += 1;
                if run * 10 >= (right - l) * 8 || *col * 10 >= (bottom - t) * 9 {
                    return None;
                }
            } else {
                run = 0;
                *col = 0;
            }
            if diff <= cutoff {
                clear += 1;
                continue;
            }
            // A narrow margin hides the antialiasing fringe at each stroke.
            for j in ((fy - 2.) as u32 / step)..=((fy + 2.) as u32 / step).min(ny - 1) {
                for i in ((fx - 2.) as u32 / step)..=((fx + 2.) as u32 / step).min(nx - 1) {
                    map[(j * nx + i) as usize] = true;
                }
            }
        }
    }
    (ink >= 6 && clear * 2 >= (right - l) * (bottom - t)).then_some(map)
}

fn vector(r: &TargetRect, paths: &str, [red, green, blue]: [u8; 3]) -> String {
    format!(
        r"{{\an7\pos({},{})\fscx100\fscy100\frz0\bord0\shad0\blur0.6\alpha&H00&\1c&H{blue:02X}{green:02X}{red:02X}&\p1}}m 0 0 l 0 0{paths}{{\p0}}",
        r.x, r.y
    )
}

// Small, deterministic marks approximate the local grain without a bitmap.
// Bound the number of paths independently of the video resolution.
fn grain(r: &TargetRect, map: &[bool], step: u32, s: &Surface) -> Vec<String> {
    let mut paths = [String::new(), String::new()];
    let nx = r.width.div_ceil(step);
    let count = map.iter().filter(|&&v| v).count();
    let stride = count.div_ceil(900).max(1);
    let mut n = 0usize;
    for (index, &covered) in map.iter().enumerate() {
        if !covered {
            continue;
        }
        n += 1;
        if !n.is_multiple_of(stride) {
            continue;
        }
        let mut seed = (index as u32).wrapping_mul(0x9e3779b9);
        seed ^= seed >> 16;
        seed = seed.wrapping_mul(0x85ebca6b);
        let left = index as u32 % nx * step;
        let top = index as u32 / nx * step;
        let width = (r.width - left).min(step);
        let height = (r.height - top).min(step);
        if width < 3 || height < 3 {
            continue;
        }
        let x = left + seed % (width / 2);
        let y = top + (seed >> 8) % (height / 2);
        let right = (x + width * 2 / 3 + 1).min(left + width);
        let bottom = (y + height * 2 / 3 + 1).min(top + height);
        let peak = if seed & 0x10000 == 0 { x } else { right };
        let path = &mut paths[(seed >> 31) as usize];
        path.push_str(&format!(" m {x} {y} l {right} {y} {peak} {bottom}"));
    }
    let delta = (s.noise * 1.6).round().clamp(4., 14.) as u8;
    paths
        .into_iter()
        .zip([
            s.center.map(|c| c.saturating_sub(delta)),
            s.center.map(|c| c.saturating_add(delta)),
        ])
        .filter(|(path, _)| !path.is_empty())
        .map(|(path, rgb)| vector(r, &path, rgb))
        .collect()
}

pub(super) fn compose<'a>(
    frame: &RgbaImage,
    others: impl Iterator<Item = &'a RgbaImage>,
    r: &TargetRect,
    size: (u32, u32),
    s: Surface,
) -> Option<Plan> {
    let step = (size.1 / 180).clamp(3, 12);
    let mut map = tiles(frame, r, size, &s, step)?;
    for other in others {
        let check = mask_surface::estimate(other, r, size)?;
        for x in [-0.5, 0.5] {
            for y in [-0.5, 0.5] {
                if color(&s, x, y)
                    .into_iter()
                    .zip(color(&check, x, y))
                    .any(|(a, b)| a.abs_diff(b) > 8)
                {
                    return None;
                }
            }
        }
        let sample = tiles(other, r, size, &check, step)?;
        let mut changed = 0;
        for (a, b) in map.iter_mut().zip(sample) {
            changed += usize::from(*a != b);
            *a |= b;
        }
        if changed * 4 > map.iter().filter(|v| **v).count() {
            return None;
        }
    }
    let nx = r.width.div_ceil(step);
    let mut base = String::new();
    let mut layers = BTreeMap::<[u8; 3], String>::new();
    let gradient = range(&s) >= 4.;
    let textured = s.noise >= 1.8;
    // Split the color budget across axes for diagonal gradients.
    let axis = |v: [f32; 3]| {
        (v.into_iter().map(f32::abs).fold(0., f32::max) / 3.)
            .ceil()
            .clamp(1., 12.) as u32
    };
    let (mut bx, mut by) = (axis(s.dx), axis(s.dy));
    while bx * by > 12 {
        if bx > by {
            bx -= 1;
        } else {
            by -= 1;
        }
    }
    let mut segments = 0;
    for (row, line) in map.chunks(nx as usize).enumerate() {
        let y = row as u32 * step;
        let end = (y + step).min(r.height);
        let mut i = 0;
        while i < nx {
            if !line[i as usize] {
                i += 1;
                continue;
            }
            let x = i * step;
            let band = |k: u32| (k * step + step / 2).min(r.width - 1) * bx / r.width;
            let key = band(i);
            i += 1;
            while i < nx && line[i as usize] && band(i) == key {
                i += 1;
            }
            let right = (i * step).min(r.width);
            segments += 1;
            if segments > 512 {
                return None;
            }
            let path = format!(" m {x} {y} l {right} {y} {right} {end} {x} {end}");
            base.push_str(&path);
            if gradient {
                let offset = |k: u32, n: u32| (k as f32 + 0.5) / n as f32 - 0.5;
                let rgb = color(
                    &s,
                    offset(key, bx),
                    offset(((y + end) / 2) * by / r.height, by),
                );
                if rgb != s.center {
                    layers.entry(rgb).or_default().push_str(&path);
                }
            }
        }
    }
    if base.is_empty() {
        return None;
    }
    let mut overlays: Vec<_> = layers
        .into_iter()
        .map(|(rgb, path)| vector(r, &path, rgb))
        .collect();
    if textured && range(&s) <= 30. {
        overlays.extend(grain(r, &map, step, &s));
    }
    Some(Plan {
        raw_text: vector(r, &base, s.center),
        surface: s,
        overlays,
        kind: match (gradient, textured) {
            (true, true) => "gradient_texture",
            (true, false) => "gradient",
            _ => "texture",
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle::direct_events::valid_text_or_drawing;
    use image::Rgba;
    fn card(gradient: bool, texture: bool) -> (RgbaImage, TargetRect) {
        let mut frame = RgbaImage::from_fn(240, 120, |x, y| {
            let grain = if texture { (x * 7 + y * 13) % 9 } else { 0 };
            let base = if gradient { 80 + y / 2 } else { 100 };
            Rgba([(base + grain) as u8, 90, 80, 255])
        });
        for y in 40..80 {
            for x in 75..95 {
                frame.put_pixel(x, y, Rgba([5, 5, 5, 255]));
            }
        }
        (
            frame,
            TargetRect {
                x: 50,
                y: 30,
                width: 140,
                height: 60,
            },
        )
    }
    #[test]
    fn adaptive_masks_preserve_flat_mode_and_emit_valid_drawings() {
        for (gradient, texture, kind) in [
            (false, false, "flat"),
            (true, false, "gradient"),
            (false, true, "texture"),
            (true, true, "gradient_texture"),
        ] {
            let (frame, r) = card(gradient, texture);
            let size = frame.dimensions();
            let s = candidate(&frame, &r, size);
            if kind == "flat" {
                assert!(s.is_none());
                continue;
            }
            let plan = compose(&frame, [&frame].into_iter(), &r, size, s.unwrap()).unwrap();
            assert_eq!(plan.kind, kind);
            assert!(plan.overlays.len() <= 14);
            if gradient {
                assert!(!plan.overlays.is_empty());
            }
            for raw in std::iter::once(&plan.raw_text).chain(&plan.overlays) {
                valid_text_or_drawing(raw).unwrap();
                assert!(raw.contains(r"\pos(50,30)"));
            }
        }
    }
    #[test]
    fn static_plan_checks_all_samples_and_scales_to_playres() {
        use crate::subtitle::mask_plan::Request;
        let (frame, r) = card(true, true);
        let scaled = TargetRect {
            x: r.x * 2,
            y: r.y * 2,
            width: r.width * 2,
            height: r.height * 2,
        };
        let req = Request {
            video: "",
            offset: 0,
            size: (480, 240),
            interval: (0, 1000),
            anchor: 500,
            source: &scaled,
            motion: None,
        };
        let mut samples = BTreeMap::from([(50, frame.clone()), (949, frame.clone())]);
        let plan = req.propose(&frame, &mut samples).unwrap().unwrap();
        assert_eq!(plan.kind, "gradient_texture");
        assert_eq!(plan.sample_times_ms, [50, 500, 949]);
        assert!(!plan.overlays.is_empty());
        for pixel in samples.get_mut(&949).unwrap().pixels_mut() {
            pixel.0[2] += 32;
        }
        assert!(req.propose(&frame, &mut samples).unwrap().is_err());
    }

    #[test]
    fn refuses_changes_and_long_rules() {
        let (frame, r) = card(true, true);
        let size = frame.dimensions();
        let s = candidate(&frame, &r, size).unwrap();
        let mut other = frame.clone();
        for pixel in other.pixels_mut() {
            pixel.0[1] += 20;
        }
        assert!(compose(&frame, [&other].into_iter(), &r, size, s).is_none());
        other = frame.clone();
        for x in 50..190 {
            other.put_pixel(x, 60, Rgba([0, 0, 0, 255]));
        }
        assert!(compose(&other, std::iter::empty(), &r, size, s).is_none());
    }
}

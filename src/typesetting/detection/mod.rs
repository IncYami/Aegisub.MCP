use crate::subtitle::{Result, error};
use crate::typesetting::TargetRect;
use crate::video::render;
pub(super) mod palette;
mod panels;
mod regions;

use serde::Serialize;

pub(super) const MAX_REGIONS: usize = 32;

#[derive(Debug, Serialize)]
pub struct Detection {
    /// Candidate IDs for each aligned row, in spatial order.
    pub rows: Vec<Vec<usize>>,
    video_time_ms: u64,
    canvas: [u32; 2],
    pub candidates: Vec<Sign>,
    pub selected_id: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sign {
    pub(super) id: usize,
    pub target: TargetRect,
    pub(super) angle_clockwise_deg: f64,
    pub(super) score: f64,
    pub(super) foreground_rgb: String,
    pub(super) background_rgb: String,
    pub(super) contrast: f64,
    pub ass_tags: String,
}

fn rgb([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn geometry(r: &regions::Region, canvas: [u32; 2], size: (u32, u32)) -> (TargetRect, f64) {
    let sx = size.0 as f64 / canvas[0] as f64;
    let sy = size.1 as f64 / canvas[1] as f64;
    let x = (r.x as f64 * sx).floor() as u32;
    let y = (r.y as f64 * sy).floor() as u32;
    let right = (((r.x + r.width) as f64 * sx).ceil() as u32).min(size.0);
    let bottom = (((r.y + r.height) as f64 * sy).ceil() as u32).min(size.1);
    let angle = (r.angle.to_radians().tan() * sy / sx).atan().to_degrees();
    let angle = if angle.abs() < 1.0 {
        0.0
    } else {
        (angle * 10.).round() / 10.
    };
    (
        TargetRect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        },
        angle,
    )
}

// Include disconnected strokes near the row. Stop at a gap between words or signs.
fn refine(frame: &image::RgbaImage, mut r: regions::Region, color: [u8; 3]) -> regions::Region {
    let ink = |x, y| {
        frame.get_pixel(x, y).0[..3]
            .iter()
            .zip(color)
            .all(|(a, b)| a.abs_diff(b) < 32)
    };
    let limit = (r.height / 3).clamp(3, 30);
    let mut left = r.x;
    let mut right = r.x + r.width;
    let column = |x| (r.y..r.y + r.height).filter(|&y| ink(x, y)).take(3).count() >= 3;
    for x in (r.x.saturating_sub(r.height * 2)..r.x).rev() {
        if left - x > limit {
            break;
        }
        if column(x) {
            left = x;
        }
    }
    for x in r.x + r.width..(r.x + r.width + r.height * 2).min(frame.width()) {
        if x - right > limit {
            break;
        }
        if column(x) {
            right = x + 1;
        }
    }
    // Estimate the baseline from the vertical spread of projected foreground pixels.
    // Use the column extrema so disconnected parts of one glyph do not count as separate letters.
    let mut spans = Vec::new();
    for x in left..right {
        let mut ys = (r.y..r.y + r.height).filter(|&y| ink(x, y));
        if let Some(first) = ys.next() {
            spans.push((
                (x - left) as f64,
                first as f64,
                ys.next_back().unwrap_or(first) as f64,
            ));
        }
    }
    if spans.len() < 8 {
        return r;
    }
    let spread = |degrees: f64| {
        let slope = degrees.to_radians().tan();
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &(x, y0, y1) in &spans {
            lo = lo.min(y0 - slope * x);
            hi = hi.max(y1 - slope * x);
        }
        hi - lo
    };
    let flat = spread(0.);
    let (angle, height) = (-30..=30)
        .map(|i| i as f64 * 0.5)
        .map(|d| (d, spread(d)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    r.angle = if flat - height >= 2. && height < flat * 0.94 {
        angle
    } else {
        0.
    };
    let pad = r.height / 10;
    if left < r.x {
        left = left.saturating_sub(pad);
    }
    if right > r.x + r.width {
        right = (right + pad).min(frame.width());
    }
    r.x = left;
    r.width = right - left;
    r
}

pub(super) fn signs(frame: &image::RgbaImage, size: (u32, u32)) -> Vec<Sign> {
    let canvas = [frame.width(), frame.height()];
    let mut output = Vec::new();
    let rotated = image::imageops::rotate90(frame);
    let mut rows: Vec<_> = regions::detect(frame)
        .into_iter()
        .map(|r| (r, false))
        .collect();
    // Detect vertical Japanese columns by turning the frame clockwise.
    // Refine vertical proposals while they still use the rotated frame axes.
    rows.extend(
        regions::detect_columns(&rotated)
            .into_iter()
            .filter_map(|r| (r.width > r.height).then_some((r, true))),
    );
    rows.sort_by(|(a, _), (b, _)| b.score.total_cmp(&a.score));
    let chart = rows.iter().filter(|(r, _)| r.score >= 0.999).count() >= 4;
    for (mut r, vertical) in rows.into_iter().take(48) {
        let work = if vertical { &rotated } else { frame };
        if r.width == 0
            || r.height == 0
            || r.x.saturating_add(r.width) > work.width()
            || r.y.saturating_add(r.height) > work.height()
            || !r.score.is_finite()
            || !r.angle.is_finite()
        {
            continue;
        }
        let crop = image::imageops::crop_imm(work, r.x, r.y, r.width, r.height).to_image();
        let Some(p) = palette::estimate(&crop) else {
            continue;
        };
        // Texture can produce a contrasting palette bin without forming text.
        // Require enough pixels to support the proposed foreground color.
        // Repeated labels provide stronger evidence than low-contrast strokes in the illustration.
        if chart && r.score < 0.999 && p.contrast < 2.0 && r.height > frame.height() / 20 {
            continue;
        }
        if grid_connected(&crop, p.foreground) {
            continue;
        }
        r = refine(work, r, p.foreground);
        if vertical {
            // `rotate90` is clockwise: map the refined box back to the source.
            let Some(y) = frame.height().checked_sub(r.x.saturating_add(r.width)) else {
                continue;
            };
            r = regions::Region {
                x: r.y,
                y,
                width: r.height,
                height: r.width,
                angle: r.angle - 90.0,
                score: r.score,
            };
        }
        let (target, angle) = geometry(&r, canvas, size);
        let [red, green, blue] = p.foreground;
        let mut tags = format!("\\1c&H{blue:02X}{green:02X}{red:02X}&");
        if angle != 0.0 {
            tags.push_str(&format!("\\frz{:.1}", -angle));
        }
        output.push(Sign {
            id: output.len() + 1,
            target,
            angle_clockwise_deg: angle,
            score: (r.score * 100.).round() / 100.,
            foreground_rgb: rgb(p.foreground),
            background_rgb: rgb(p.background),
            contrast: (p.contrast * 100.).round() / 100.,
            ass_tags: tags,
        });
        if output.len() == MAX_REGIONS {
            break;
        }
    }
    output
}

/// Reject one connected grid stroke network, which is common in patterned art.
/// Text strokes can touch within a glyph, but should not span most of both axes.
fn grid_connected(crop: &image::RgbaImage, color: [u8; 3]) -> bool {
    use std::collections::VecDeque;

    let (width, height) = crop.dimensions();
    let mut ink = vec![false; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            ink[(y * width + x) as usize] = crop.get_pixel(x, y).0[..3]
                .iter()
                .zip(color)
                .all(|(a, b)| a.abs_diff(b) < 32);
        }
    }
    let mut seen = vec![false; ink.len()];
    for start in 0..ink.len() {
        if !ink[start] || seen[start] {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        let (mut x0, mut x1, mut y0, mut y1, mut area) = (width, 0, height, 0, 0u32);
        while let Some(index) = queue.pop_front() {
            let x = index as u32 % width;
            let y = index as u32 / width;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            area += 1;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= width as i32 || ny >= height as i32 {
                        continue;
                    }
                    let next = (ny as u32 * width + nx as u32) as usize;
                    if ink[next] && !seen[next] {
                        seen[next] = true;
                        queue.push_back(next);
                    }
                }
            }
        }
        if x1 - x0 + 1 >= width * 3 / 4
            && y1 - y0 + 1 >= height * 3 / 4
            && area >= (width * height / 100).max(12)
        {
            return true;
        }
    }
    false
}

fn aligned_rows(signs: &[Sign]) -> Vec<Vec<usize>> {
    let mut sorted: Vec<_> = signs.iter().collect();
    sorted.sort_by_key(|s| (s.target.y, s.target.x));
    let mut groups: Vec<Vec<usize>> = vec![];
    for s in sorted {
        let t = &s.target;
        let group = groups.iter_mut().rev().find(|ids| {
            let a = &signs[ids[0] - 1].target;
            let smaller = a.height.min(t.height);
            a.y.abs_diff(t.y) <= smaller / 3 && a.height.max(t.height) <= smaller * 2
        });
        if let Some(g) = group {
            g.push(s.id)
        } else {
            groups.push(vec![s.id])
        }
    }
    for g in &mut groups {
        g.sort_by_key(|&id| signs[id - 1].target.x);
    }
    groups
}

impl Detection {
    pub fn selected(&self) -> Option<&Sign> {
        self.selected_id.and_then(|id| self.candidates.get(id - 1))
    }
}

pub(super) fn sample(video: &str, time: u64, offset: i64) -> Result<(u64, image::RgbaImage)> {
    let video_time_ms = time
        .checked_add_signed(offset)
        .filter(|n| *n <= 2_147_483_647)
        .ok_or_else(|| error("Video timestamp out of range"))?;
    let (w, h) = render::dimensions(video)?;
    let scale = 1.0_f64.min(1920.0 / w.max(h) as f64);
    let canvas = [
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    ];
    let frame = render::render(Some(video), None, time, offset, canvas[0], canvas[1])?;
    Ok((video_time_ms, frame))
}

pub(super) fn detect(
    video: &str,
    time: u64,
    offset: i64,
    size: (u32, u32),
    id: Option<usize>,
) -> Result<(Detection, image::RgbaImage)> {
    let (video_time_ms, frame) = sample(video, time, offset)?;
    let canvas = [frame.width(), frame.height()];
    let candidates = signs(&frame, size);
    let selected_id = select(&candidates, id)?;
    Ok((
        Detection {
            rows: aligned_rows(&candidates),
            video_time_ms,
            canvas,
            candidates,
            selected_id,
        },
        frame,
    ))
}

fn select(signs: &[Sign], id: Option<usize>) -> Result<Option<usize>> {
    match (id, signs) {
        (Some(n), _) if n == 0 || n > signs.len() => Err(error("Invalid region_id for this frame")),
        (Some(n), _) => Ok(Some(n)),
        (None, [s]) if s.score >= 0.80 && s.contrast >= 2.0 => Ok(Some(1)),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_geometry_to_script_units() {
        let r = regions::Region {
            x: 20,
            y: 10,
            width: 80,
            height: 32,
            angle: 12.,
            score: 0.8,
        };
        let (b, angle) = geometry(&r, [640, 360], (1280, 720));
        assert_eq!((b.x, b.y, b.width, b.height), (40, 20, 160, 64));
        assert_eq!(angle, 12.);
        assert_eq!(rgb([20, 31, 255]), "#141FFF");
    }
    fn draw_row(frame: &mut image::RgbaImage, top: u32, step: u32) {
        for n in 0..6 {
            let left = 36 + n * 28;
            for y in 0..22 {
                for x in 0..16 {
                    if x < 4 || y < 4 || (9..13).contains(&y) || y >= 18 {
                        frame.put_pixel(
                            left + x,
                            top + y + n * step,
                            image::Rgba([228, 176, 60, 255]),
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn detects_color_and_maps_clockwise_tilt_to_ass() {
        let mut frame = image::RgbaImage::from_pixel(280, 140, image::Rgba([18, 20, 40, 255]));
        draw_row(&mut frame, 40, 3);
        let candidates = signs(&frame, (560, 280));
        assert_eq!(select(&candidates, None).unwrap(), Some(1));
        let c = &candidates[0];
        assert_eq!(c.foreground_rgb, "#E4B03C");
        assert_eq!(c.background_rgb, "#121428");
        assert!(c.ass_tags.contains(r"\1c&H3CB0E4&"));
        assert!(c.ass_tags.contains(r"\frz-"));
        assert!((c.angle_clockwise_deg - 6.).abs() <= 1.);
        assert!(c.target.width >= 310);
    }
    #[test]
    fn ambiguous_and_low_contrast_rows_need_confirmation() {
        let mut frame = image::RgbaImage::from_pixel(280, 150, image::Rgba([18, 20, 40, 255]));
        draw_row(&mut frame, 24, 0);
        draw_row(&mut frame, 100, 0);
        let mut rows = signs(&frame, (280, 150));
        assert_eq!(rows.len(), 2);
        assert_eq!(select(&rows, None).unwrap(), None);
        assert_eq!(select(&rows, Some(2)).unwrap(), Some(2));
        assert!(select(&rows, Some(0)).is_err());
        assert!(select(&rows, Some(3)).is_err());
        rows.truncate(1);
        rows[0].contrast = 1.5;
        assert_eq!(select(&rows, None).unwrap(), None);
        rows[0].contrast = 8.;
        rows[0].score = 0.4;
        assert_eq!(select(&rows, None).unwrap(), None);
    }

    #[test]
    fn repeated_labels_are_separate_and_ordered_by_position() {
        let mut img = image::RgbaImage::from_pixel(800, 360, image::Rgba([255; 4]));
        for i in 0..7 {
            for j in 0..8 {
                for x in 0..4 {
                    for y in 0..14 {
                        img.put_pixel(
                            20 + i * 110 + j * 8 + x,
                            120 + (6 - i) % 4 + y,
                            image::Rgba([30, 30, 30, 255]),
                        );
                    }
                }
            }
        }
        let signs = signs(&img, (1600, 720));
        let groups = aligned_rows(&signs);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 7);
        for (i, id) in groups[0].iter().enumerate() {
            let t = &signs[*id - 1].target;
            assert!(t.x.abs_diff(40 + 220 * i as u32) < 14);
        }
    }
    #[test]
    fn uniform_video_has_no_target() {
        let frame = image::RgbaImage::from_pixel(320, 180, image::Rgba([90, 80, 30, 255]));
        assert!(signs(&frame, (320, 180)).is_empty());
        assert!(select(&[], Some(1)).is_err());
        assert_eq!(select(&[], None).unwrap(), None);
    }

    #[test]
    fn sparse_vertical_letters_are_proposed_in_original_coordinates() {
        let mut frame = image::RgbaImage::from_pixel(160, 180, image::Rgba([24, 100, 68, 255]));
        // Three separated glyph-like marks form one vertical sign column.
        for (top, left) in [(35, 76), (72, 82), (109, 74)] {
            for (dx, dy, w, h) in [(0, 0, 5, 19), (0, 0, 16, 5), (0, 14, 16, 5), (11, 0, 5, 19)] {
                for y in top + dy..top + dy + h {
                    for x in left + dx..left + dx + w {
                        frame.put_pixel(x, y, image::Rgba([15, 20, 22, 255]));
                    }
                }
            }
        }
        let found = signs(&frame, (160, 180));
        assert!(found.iter().any(|s| s.target.height > s.target.width));
    }

    #[test]
    fn textured_grid_does_not_trigger_automatic_selection() {
        let mut frame = image::RgbaImage::from_fn(320, 180, |x, y| {
            let n = ((x * 37 + y * 71 + (x * y) % 101) % 33) as u8;
            image::Rgba([40 + n, 90 + n, 55 + n / 2, 255])
        });
        // Add a pale gridded overlay, which otherwise supplies many compact edges.
        for x in (15..310).step_by(30) {
            for y in 10..170 {
                frame.put_pixel(x, y, image::Rgba([190, 170, 180, 255]));
            }
        }
        for y in (15..170).step_by(25) {
            for x in 10..310 {
                frame.put_pixel(x, y, image::Rgba([190, 170, 180, 255]));
            }
        }
        let found = signs(&frame, (320, 180));
        assert_eq!(select(&found, None).unwrap(), None, "{found:?}");
    }

    #[test]
    fn connected_regular_grid_is_rejected_but_glyph_strokes_are_kept() {
        let mut grid = image::RgbaImage::from_pixel(160, 100, image::Rgba([240, 230, 220, 255]));
        for x in (10..160).step_by(30) {
            for y in 0..100 {
                grid.put_pixel(x, y, image::Rgba([15, 20, 25, 255]));
            }
        }
        for y in (10..100).step_by(25) {
            for x in 0..160 {
                grid.put_pixel(x, y, image::Rgba([15, 20, 25, 255]));
            }
        }
        assert!(grid_connected(&grid, [15, 20, 25]));

        let mut text = image::RgbaImage::from_pixel(220, 50, image::Rgba([240, 230, 220, 255]));
        draw_row(&mut text, 12, 0);
        assert!(!grid_connected(&text, [228, 176, 60]));
    }
}

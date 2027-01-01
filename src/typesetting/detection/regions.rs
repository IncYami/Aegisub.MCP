//! Local, dependency-free text region proposals for rendered frames.
//!
//! The detector is deliberately conservative: it proposes compact rows from
//! high-contrast connected components and leaves color and final fitting to
//! the caller.

use image::RgbaImage;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Clockwise degrees in image coordinates.
    pub angle: f64,
    /// Heuristic confidence in the range 0..=1.
    pub score: f64,
}

#[derive(Clone, Copy, Debug)]
struct Blob {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    area: usize,
}

impl Blob {
    fn width(self) -> usize {
        self.x1 - self.x0 + 1
    }
    fn height(self) -> usize {
        self.y1 - self.y0 + 1
    }
    fn cx(self) -> f64 {
        (self.x0 + self.x1) as f64 * 0.5
    }
    fn cy(self) -> f64 {
        (self.y0 + self.y1) as f64 * 0.5
    }
}

/// Find likely text rows in an image. Work on a grid no larger than 1.5M cells.
pub(super) fn detect(image: &RgbaImage) -> Vec<Region> {
    detect_rows(image, false)
}

/// Find vertical lettering in a frame rotated clockwise by the caller.
pub(super) fn detect_columns(image: &RgbaImage) -> Vec<Region> {
    detect_rows(image, true)
}

fn detect_rows(image: &RgbaImage, columns: bool) -> Vec<Region> {
    let (iw, ih) = image.dimensions();
    if iw < 12 || ih < 12 {
        return Vec::new();
    }
    let step = (((u64::from(iw) * u64::from(ih)) as f64 / 1_500_000.0)
        .sqrt()
        .ceil() as u32)
        .max(1);
    let w = iw.div_ceil(step) as usize;
    let h = ih.div_ceil(step) as usize;
    let mut gray = vec![0u8; w * h];
    for gy in 0..h {
        for gx in 0..w {
            let p = image.get_pixel(
                (gx as u32 * step).min(iw - 1),
                (gy as u32 * step).min(ih - 1),
            );
            let [r, g, b, _] = p.0;
            gray[gy * w + gx] =
                ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8;
        }
    }
    let mut proposals = if columns {
        Vec::new()
    } else {
        super::panels::detect(image)
    };
    for bright in [false, true] {
        let mask = threshold(&gray, w, h, bright);
        let blobs = components(&mask, w, h);
        proposals.extend(group_rows(&blobs, step, iw, ih, columns));
    }
    deduplicate(proposals)
}

fn threshold(gray: &[u8], w: usize, h: usize, bright: bool) -> Vec<bool> {
    let mut integral = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u64;
        for x in 0..w {
            row += u64::from(gray[y * w + x]);
            integral[(y + 1) * (w + 1) + x + 1] = integral[y * (w + 1) + x + 1] + row;
        }
    }
    let radius = ((w.min(h) / 28).clamp(5, 24)) as isize;
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let x0 = (x as isize - radius).max(0) as usize;
            let y0 = (y as isize - radius).max(0) as usize;
            let x1 = (x as isize + radius + 1).min(w as isize) as usize;
            let y1 = (y as isize + radius + 1).min(h as isize) as usize;
            let sum = integral[y1 * (w + 1) + x1] + integral[y0 * (w + 1) + x0]
                - integral[y0 * (w + 1) + x1]
                - integral[y1 * (w + 1) + x0];
            let mean = sum as f64 / ((x1 - x0) * (y1 - y0)) as f64;
            let v = f64::from(gray[y * w + x]);
            out[y * w + x] = if bright {
                v > mean + 13.0
            } else {
                v + 13.0 < mean
            };
        }
    }
    out
}

fn components(mask: &[bool], w: usize, h: usize) -> Vec<Blob> {
    let mut seen = vec![false; mask.len()];
    let mut blobs = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        let mut q = VecDeque::from([start]);
        seen[start] = true;
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        let mut area = 0;
        while let Some(i) = q.pop_front() {
            let x = i % w;
            let y = i / w;
            area += 1;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let ni = ny as usize * w + nx as usize;
                    if mask[ni] && !seen[ni] {
                        seen[ni] = true;
                        q.push_back(ni);
                    }
                }
            }
        }
        // Full-frame and edge-connected graphics often come from panels or borders.
        if area >= 2 && area <= mask.len() / 8 && x0 > 0 && y0 > 0 && x1 + 1 < w && y1 + 1 < h {
            blobs.push(Blob {
                x0,
                y0,
                x1,
                y1,
                area,
            });
        }
    }
    blobs
}

fn group_rows(blobs: &[Blob], step: u32, iw: u32, ih: u32, columns: bool) -> Vec<Region> {
    if blobs.is_empty() {
        return Vec::new();
    }
    let mut glyphs: Vec<_> = blobs
        .iter()
        .copied()
        .filter(|b| {
            let h = b.height();
            let w = b.width();
            h >= 5
                && w <= 3 * h
                && b.area >= 8
                && b.area * 100 >= w * h * 7
                && h * step as usize <= ih as usize / 3
        })
        .collect();
    // Keep neighboring glyphs of comparable scale together. Do not let small scene details set the line height.
    glyphs.sort_by_key(|b| b.x0);
    let mut rows: Vec<Vec<Blob>> = Vec::new();
    for b in glyphs {
        let row = rows
            .iter_mut()
            .rev()
            .take(64)
            .filter_map(|row| {
                let last = row.last()?;
                let h = last.height().max(b.height());
                let gap = b.x0.saturating_sub(last.x1);
                let dy = (b.cy() - last.cy()).abs();
                let drift = if columns { 1.25 } else { 0.62 };
                if h > last.height().min(b.height()) * 3 || gap > h * 3 || dy > h as f64 * drift {
                    return None;
                }
                Some((row, dy + gap as f64 * 0.1))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((row, _)) = row {
            row.push(b);
        } else {
            rows.push(vec![b]);
        }
    }
    let mut result = Vec::new();
    for mut row in rows {
        if row.len() < 2 {
            continue;
        }
        row.sort_by(|a, b| a.cx().total_cmp(&b.cx()));
        let hmed = median(row.iter().map(|b| b.height() as f64).collect());
        let mut runs: Vec<Vec<Blob>> = vec![vec![row[0]]];
        for pair in row.windows(2) {
            let gap = pair[1].x0.saturating_sub(pair[0].x1 + 1) as f64;
            if gap > (hmed * 3.2).max(8.0) {
                runs.push(Vec::new());
            }
            runs.last_mut().unwrap().push(pair[1]);
        }
        for run in runs.into_iter().filter(|r| r.len() >= 2) {
            let n = run.len() as f64;
            let mx = run.iter().map(|b| b.cx()).sum::<f64>() / n;
            let my = run.iter().map(|b| b.cy()).sum::<f64>() / n;
            let denom = run.iter().map(|b| (b.cx() - mx).powi(2)).sum::<f64>();
            let slope = if denom > 0.0 {
                run.iter()
                    .map(|b| (b.cx() - mx) * (b.cy() - my))
                    .sum::<f64>()
                    / denom
            } else {
                0.0
            };
            let angle = slope.atan().to_degrees();
            let maximum_angle = if columns { 45.0 } else { 15.0 };
            if angle.abs() > maximum_angle {
                continue;
            }
            let residual = (run
                .iter()
                .map(|b| (b.cy() - (my + slope * (b.cx() - mx))).powi(2))
                .sum::<f64>()
                / n)
                .sqrt();
            let x0 = run.iter().map(|b| b.x0).min().unwrap();
            let x1 = run.iter().map(|b| b.x1).max().unwrap();
            let y0 = run.iter().map(|b| b.y0).min().unwrap();
            let y1 = run.iter().map(|b| b.y1).max().unwrap();
            let pad = (hmed * 0.18).round() as usize;
            let sx = x0.saturating_sub(pad) * step as usize;
            let sy = y0.saturating_sub(pad) * step as usize;
            let ex = ((x1 + 1 + pad) * step as usize).min(iw as usize);
            let ey = ((y1 + 1 + pad) * step as usize).min(ih as usize);
            let bw = ex.saturating_sub(sx);
            let bh = ey.saturating_sub(sy);
            // Text rows have repeated glyph-scale components, limited height, and a modest fill ratio.
            let fill = run.iter().map(|b| b.area).sum::<usize>() as f64
                / ((x1 - x0 + 1) * (y1 - y0 + 1)) as f64;
            if bw < (hmed * step as f64 * 1.35) as usize
                || bh > (ih as f64 * 0.38) as usize
                || fill < 0.025
            {
                continue;
            }
            let regularity = 1.0 - (residual / hmed.max(1.0)).min(1.0);
            let density = (run.len() as f64 / 5.0).min(1.0);
            let score =
                (regularity * 0.45 + density * 0.35 + (hmed / 15.).min(1.) * 0.2).clamp(0.0, 1.0);
            result.push(Region {
                x: sx as u32,
                y: sy as u32,
                width: bw as u32,
                height: bh as u32,
                angle,
                score,
            });
        }
    }
    result
}

fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn deduplicate(mut regions: Vec<Region>) -> Vec<Region> {
    regions.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Region> = Vec::new();
    for r in regions {
        let duplicate = kept.iter().any(|k| {
            let ix = r.x.max(k.x);
            let iy = r.y.max(k.y);
            let ex = (r.x + r.width).min(k.x + k.width);
            let ey = (r.y + r.height).min(k.y + k.height);
            let inter = ex.saturating_sub(ix) as u64 * ey.saturating_sub(iy) as u64;
            let union = u64::from(r.width) * u64::from(r.height)
                + u64::from(k.width) * u64::from(k.height)
                - inter;
            let smaller = u64::from(r.width * r.height).min(u64::from(k.width * k.height));
            inter * 10 >= smaller * 9 || inter * 2 > union
        });
        if !duplicate {
            kept.push(r);
            if kept.len() == 48 {
                break;
            }
        }
    }
    kept.sort_by(|a, b| a.y.cmp(&b.y).then(a.x.cmp(&b.x)));
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign(light_text: bool) -> RgbaImage {
        let mut img = RgbaImage::from_pixel(
            320,
            120,
            if light_text {
                image::Rgba([20, 25, 30, 255])
            } else {
                image::Rgba([235, 230, 220, 255])
            },
        );
        let color = if light_text {
            image::Rgba([245, 245, 240, 255])
        } else {
            image::Rgba([15, 20, 25, 255])
        };
        // Repeated block glyphs stand in for Latin or Japanese character strokes.
        for gx in [45, 72, 99, 126, 153, 180] {
            for (dx, dy, ww, hh) in [
                (0, 0, 4, 22),
                (0, 0, 17, 4),
                (0, 9, 15, 4),
                (0, 18, 17, 4),
                (13, 0, 4, 22),
            ] {
                for y in dy..dy + hh {
                    for x in dx..dx + ww {
                        img.put_pixel(gx + x, 46 + y, color);
                    }
                }
            }
        }
        img
    }

    #[test]
    fn finds_dark_and_light_text_rows() {
        for light in [false, true] {
            let regions = detect(&sign(light));
            assert!(!regions.is_empty(), "polarity={light}");
            assert!(regions.iter().any(|r| r.y < 80 && r.width > 100));
            assert!(regions.iter().all(|r| r.score >= 0.0 && r.score <= 1.0));
        }
    }

    #[test]
    fn ignores_uniform_image_and_small_noise() {
        assert!(
            detect(&RgbaImage::from_pixel(
                200,
                100,
                image::Rgba([80, 80, 80, 255])
            ))
            .is_empty()
        );
        let mut img = RgbaImage::from_pixel(200, 100, image::Rgba([240, 240, 240, 255]));
        img.put_pixel(80, 50, image::Rgba([0, 0, 0, 255]));
        assert!(detect(&img).is_empty());
    }
}

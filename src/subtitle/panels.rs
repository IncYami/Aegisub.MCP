//! Recover separate labels in charts and other scenes with a dominant flat background.
use super::regions::Region;
use image::RgbaImage;
use std::ops::Range;

fn runs(span: Range<usize>, gap: usize, active: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for i in span.filter(|&i| active(i)) {
        if let Some(last) = groups.last_mut()
            && i - last.end < gap
        {
            last.end = i + 1;
        } else {
            groups.push(i..i + 1);
        }
    }
    groups
}

pub(super) fn detect(frame: &RgbaImage) -> Vec<Region> {
    let (w, h) = (frame.width() as usize, frame.height() as usize);
    if w < 32 || h < 24 || w * h > 4_000_000 {
        return vec![];
    }
    let mut bins = [0usize; 16];
    let gray: Vec<_> = frame
        .pixels()
        .map(|p| {
            let v = ((p[0] as u16 + 2 * p[1] as u16 + p[2] as u16) / 4) as u8;
            bins[(v / 16) as usize] += 1;
            v
        })
        .collect();
    let (bin, &count) = bins.iter().enumerate().max_by_key(|p| p.1).unwrap();
    if count * 3 < w * h {
        return vec![];
    }
    let bg = (bin * 16 + 8) as u8;
    let ink = |x: usize, y: usize| gray[y * w + x].abs_diff(bg) > 54;
    let gap = (h / 360).clamp(2, 5);
    let bands = runs(0..h, gap, |y| {
        (0..w).filter(|&x| ink(x, y)).take(3).count() == 3
    });
    let mut labels = vec![];
    for band in bands {
        if band.len() < 6 || band.len() > h / 3 {
            continue;
        }
        let groups = runs(0..w, (band.len() / 2).clamp(8, 30), |x| {
            band.clone().any(|y| ink(x, y))
        });
        for group in groups {
            if group.len() < 10 {
                continue;
            }
            // Split stacked labels locally. A descender in another column must not join rows.
            for ys in runs(band.clone(), gap, |y| group.clone().any(|x| ink(x, y))) {
                let height = ys.len();
                if height < 6 || height > h / 6 {
                    continue;
                }
                for xs in runs(group.clone(), (height * 3 / 4).max(5), |x| {
                    ys.clone().any(|y| ink(x, y))
                }) {
                    let width = xs.len();
                    if width * 2 < height * 3 || width < 14 || width > height * 35 {
                        continue;
                    }
                    let mut pixels = 0;
                    let mut transitions = 0;
                    let mut active_rows = 0;
                    for y in ys.clone() {
                        let mut prior = false;
                        let mut starts = 0;
                        for x in xs.clone() {
                            let dark = ink(x, y);
                            pixels += usize::from(dark);
                            starts += usize::from(dark && !prior);
                            prior = dark;
                        }
                        transitions += starts;
                        active_rows += usize::from(starts >= 3);
                    }
                    let fill = pixels as f64 / (width * height) as f64;
                    if !(0.10..=0.72).contains(&fill)
                        || active_rows * 2 < height
                        || transitions < width
                    {
                        continue;
                    }
                    let pad = (height / 6).clamp(3, 6);
                    let x = xs.start.saturating_sub(pad);
                    let y = ys.start.saturating_sub(pad);
                    let right = (xs.end + pad).min(w);
                    let bottom = (ys.end + pad).min(h);
                    // Reject fragments that touch ink outside the proposed box.
                    if (x..right).any(|i| ink(i, y) || ink(i, bottom - 1))
                        || (y..bottom).any(|j| ink(x, j) || ink(right - 1, j))
                    {
                        continue;
                    }
                    labels.push(Region {
                        x: x as u32,
                        y: y as u32,
                        width: (right - x) as u32,
                        height: (bottom - y) as u32,
                        angle: 0.,
                        score: 0.94,
                    });
                }
            }
        }
    }
    // Repeated, horizontally aligned labels outrank isolated illustration details.
    labels.truncate(256);
    let mut support = vec![0; labels.len()];
    for (i, a) in labels.iter().enumerate() {
        for b in &labels {
            if a.y.abs_diff(b.y) <= a.height.min(b.height) / 4
                && a.height.max(b.height) <= 2 * a.height.min(b.height)
            {
                support[i] += 1;
            }
        }
    }
    for (r, n) in labels.iter_mut().zip(support) {
        if n >= 2 {
            r.score = 1.;
        }
    }
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn separates_columns_and_stacked_rows_in_both_polarities() {
        for bg in [0u8, 255] {
            let mut img = RgbaImage::from_pixel(640, 360, Rgba([bg, bg, bg, 255]));
            let ink = Rgba([255 - bg, 255 - bg, 255 - bg, 255]);
            for x in 0..640 {
                img.put_pixel(x, 96, ink);
            }
            for col in 0..7 {
                for (y, n) in [(110, 8), (135, 5)] {
                    for i in 0..n {
                        for x in 0..4 {
                            for j in 0..14 {
                                img.put_pixel(20 + col * 86 + 8 * i + x, y + j, ink);
                            }
                        }
                    }
                }
            }
            let rows = detect(&img);
            assert_eq!(rows.len(), 14);
            assert!(rows.iter().all(|r| r.width < 86 && r.height < 25));
        }
    }
}

use super::TargetRect;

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

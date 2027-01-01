//! Estimate a locally smooth background surface outside a source rectangle.

use crate::typesetting::TargetRect;
use image::RgbaImage;

const MAX_NOISE: f32 = 10.0;
const MIN_INLIER_FRACTION: f32 = 0.72;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Surface {
    pub center: [u8; 3],
    /// Total RGB change from the left edge to the right edge of the box.
    pub dx: [f32; 3],
    /// Total RGB change from the top edge to the bottom edge of the box.
    pub dy: [f32; 3],
    /// Robust local RGB deviation in 0..255 levels.
    pub noise: f32,
}

#[derive(Clone, Copy)]
struct Sample {
    x: f64,
    y: f64,
    rgb: [f64; 3],
}

/// Fit a conservative linear RGB surface from narrow bands outside `rect`.
/// Text and other sparse marks are tolerated as outliers. A textured or
/// illustrated background fails the residual and inlier checks.
pub(super) fn estimate(frame: &RgbaImage, rect: &TargetRect, size: (u32, u32)) -> Option<Surface> {
    if frame.width() == 0
        || frame.height() == 0
        || size.0 == 0
        || size.1 == 0
        || rect.width == 0
        || rect.height == 0
    {
        return None;
    }
    let sx = frame.width() as f64 / size.0 as f64;
    let sy = frame.height() as f64 / size.1 as f64;
    let left = (rect.x as f64 * sx).floor() as i64;
    let top = (rect.y as f64 * sy).floor() as i64;
    let right = ((rect.x as f64 + rect.width as f64) * sx).ceil() as i64;
    let bottom = ((rect.y as f64 + rect.height as f64) * sy).ceil() as i64;
    let (fw, fh) = (frame.width() as i64, frame.height() as i64);
    if left < 1 || top < 1 || right >= fw || bottom >= fh || right <= left || bottom <= top {
        return None;
    }
    let (w, h) = ((right - left) as f64, (bottom - top) as f64);
    let band_x = ((w * 0.10).round() as i64).clamp(3, 24);
    let band_y = ((h * 0.10).round() as i64).clamp(3, 24);
    if left - band_x < 0 || top - band_y < 0 || right + band_x > fw || bottom + band_y > fh {
        return None;
    }

    let mut samples = Vec::new();
    for y in (top - band_y)..(bottom + band_y) {
        for x in (left - band_x)..(right + band_x) {
            if x >= left && x < right && y >= top && y < bottom {
                continue;
            }
            let p = frame.get_pixel(x as u32, y as u32).0;
            if p[3] < 250 {
                continue;
            }
            samples.push(Sample {
                x: (x as f64 - (left + right) as f64 / 2.0) / w,
                y: (y as f64 - (top + bottom) as f64 / 2.0) / h,
                rgb: [p[0] as f64, p[1] as f64, p[2] as f64],
            });
        }
    }
    if samples.len() < 32 {
        return None;
    }

    let mut keep = vec![true; samples.len()];
    let mut coefficients = [[0.0; 3]; 3];
    for _ in 0..3 {
        for (c, coef) in coefficients.iter_mut().enumerate() {
            *coef = fit_plane(&samples, &keep, c)?;
        }
        let residuals: Vec<f64> = samples
            .iter()
            .map(|s| {
                (0..3)
                    .map(|c| (s.rgb[c] - predict(coefficients[c], s.x, s.y)).abs())
                    .fold(0.0, f64::max)
            })
            .collect();
        let median = median(&residuals)?;
        let threshold = (median * 3.0 + 2.0).clamp(6.0, 24.0);
        keep.iter_mut()
            .zip(residuals)
            .for_each(|(k, r)| *k = r <= threshold);
    }
    let inliers = keep.iter().filter(|&&k| k).count();
    if inliers as f32 / (samples.len() as f32) < MIN_INLIER_FRACTION {
        return None;
    }
    for (c, coef) in coefficients.iter_mut().enumerate() {
        *coef = fit_plane(&samples, &keep, c)?;
    }

    let mut residuals = Vec::with_capacity(inliers);
    for (s, &valid) in samples.iter().zip(&keep) {
        if valid {
            residuals.push(
                (0..3)
                    .map(|c| (s.rgb[c] - predict(coefficients[c], s.x, s.y)).abs())
                    .fold(0.0, f64::max),
            );
        }
    }
    let noise = median(&residuals)? as f32 * 1.4826;
    if !noise.is_finite() || noise > MAX_NOISE {
        return None;
    }
    let center = std::array::from_fn(|c| coefficients[c][0].round().clamp(0.0, 255.0) as u8);
    let dx = std::array::from_fn(|c| coefficients[c][1] as f32);
    let dy = std::array::from_fn(|c| coefficients[c][2] as f32);
    if dx
        .iter()
        .chain(dy.iter())
        .any(|v| !v.is_finite() || v.abs() > 180.0)
    {
        return None;
    }
    Some(Surface {
        center,
        dx,
        dy,
        noise,
    })
}

fn predict(coef: [f64; 3], x: f64, y: f64) -> f64 {
    coef[0] + coef[1] * x + coef[2] * y
}

fn fit_plane(samples: &[Sample], keep: &[bool], channel: usize) -> Option<[f64; 3]> {
    let mut a = [[0.0; 4]; 3];
    for (s, &valid) in samples.iter().zip(keep) {
        if !valid {
            continue;
        }
        let v = [1.0, s.x, s.y];
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += v[i] * v[j];
            }
            a[i][3] += v[i] * s.rgb[channel];
        }
    }
    for pivot in 0..3 {
        let best = (pivot..3).max_by(|&i, &j| a[i][pivot].abs().total_cmp(&a[j][pivot].abs()))?;
        if a[best][pivot].abs() < 1e-9 {
            return None;
        }
        a.swap(pivot, best);
        let d = a[pivot][pivot];
        for entry in &mut a[pivot][pivot..] {
            *entry /= d;
        }
        let row = a[pivot];
        for (i, other) in a.iter_mut().enumerate() {
            if i == pivot {
                continue;
            }
            let f = other[pivot];
            for (v, p) in other.iter_mut().zip(row) {
                *v -= f * p;
            }
        }
    }
    Some([a[0][3], a[1][3], a[2][3]])
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    Some(sorted[sorted.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn rect() -> TargetRect {
        TargetRect {
            x: 40,
            y: 30,
            width: 40,
            height: 30,
        }
    }

    fn gradient() -> RgbaImage {
        let mut image = RgbaImage::new(120, 90);
        for y in 0..90 {
            for x in 0..120 {
                let r = (100.0 + x as f32 * 0.5 + y as f32 * 0.2).round() as u8;
                image.put_pixel(x, y, Rgba([r, 80, 150, 255]));
            }
        }
        image
    }

    #[test]
    fn estimates_horizontal_and_vertical_gradient() {
        let surface = estimate(&gradient(), &rect(), (120, 90)).unwrap();
        assert!((surface.center[0] as i32 - 139).abs() <= 1, "{surface:?}");
        assert!((surface.dx[0] - 20.0).abs() < 1.0, "{surface:?}");
        assert!((surface.dy[0] - 6.0).abs() < 1.0, "{surface:?}");
        assert!(surface.noise < 1.0, "{surface:?}");
    }

    #[test]
    fn tolerates_sparse_external_marks() {
        let mut image = gradient();
        for y in 24..27 {
            for x in 44..76 {
                image.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        assert!(estimate(&image, &rect(), (120, 90)).is_some());
    }

    #[test]
    fn refuses_complex_illustration() {
        let mut image = gradient();
        for y in 25..65 {
            for x in 35..85 {
                if (x / 3 + y / 4) % 2 == 0 {
                    image.put_pixel(x, y, Rgba([25, 210, 30, 255]));
                }
            }
        }
        assert!(estimate(&image, &rect(), (120, 90)).is_none());
    }

    #[test]
    fn rejects_bad_geometry_and_transparency() {
        let mut image = gradient();
        assert!(estimate(&image, &rect(), (0, 90)).is_none());
        assert!(
            estimate(
                &image,
                &TargetRect {
                    x: 1,
                    y: 1,
                    width: 40,
                    height: 30
                },
                (120, 90)
            )
            .is_none()
        );
        for y in 20..70 {
            for x in 30..90 {
                image.put_pixel(x, y, Rgba([80, 80, 80, 0]));
            }
        }
        assert!(estimate(&image, &rect(), (120, 90)).is_none());
    }
}

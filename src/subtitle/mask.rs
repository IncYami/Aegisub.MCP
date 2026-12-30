//! Conservative background color measurement for a known subtitle region.

use super::typeset::TargetRect;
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

    // A three-pixel ring leaves room for the usual small gap around lettering.
    let pad = 3_i64;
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
    let ring_match = ring.iter().filter(|&&p| near(p, background)).count();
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
                ink += 1;
                run += 1;
                *col += 1;
                if run * 10 >= (r - l) * 8 || *col * 10 >= (b - t) * 9 {
                    return Err("A long stroke crosses the target.");
                }
            } else {
                run = 0;
                *col = 0;
            }
        }
    }
    let area = (r - l) * (b - t);
    if ink < 6 || (clear as f64) / (area as f64) < MIN_INTERIOR_MATCH {
        return Err("Check the lettering and background coverage.");
    }
    Ok(background)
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
    }

    #[test]
    fn refuses_a_rule_crossing_the_target_edge() {
        let mut image = frame();
        for x in 300..430 {
            image.put_pixel(x, 834, image::Rgba([30, 30, 30, 255]));
        }
        assert!(measure(&image, &target(), (1920, 1080)).is_err());
    }
}

use image::RgbaImage;

pub(in crate::typesetting) struct Palette {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub contrast: f64,
}

const BINS: usize = 16;
const BIN_SIZE: f64 = 16.0;

fn bin(color: [u8; 3]) -> usize {
    ((color[0] as usize >> 4) << 8) | ((color[1] as usize >> 4) << 4) | (color[2] as usize >> 4)
}

fn center(index: usize) -> [f64; 3] {
    [
        ((index >> 8) & 15) as f64 * BIN_SIZE + 7.5,
        ((index >> 4) & 15) as f64 * BIN_SIZE + 7.5,
        (index & 15) as f64 * BIN_SIZE + 7.5,
    ]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Estimate the dominant scene color and contrasting lettering color in a tight crop.
pub(in crate::typesetting) fn estimate(image: &RgbaImage) -> Option<Palette> {
    let (width, height) = image.dimensions();
    let total = (width as usize).checked_mul(height as usize)?;
    if total < 4 {
        return None;
    }

    let mut bins = vec![(0u64, [0u64; 3], 0u64); BINS * BINS * BINS];
    let mut opaque = 0;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] == 0 {
            continue;
        }
        let entry = &mut bins[bin([pixel[0], pixel[1], pixel[2]])];
        entry.0 += 1;
        opaque += 1;
        if x == 0 || y == 0 || x + 1 == width || y + 1 == height {
            entry.2 += 1;
        }
        for (sum, value) in entry.1.iter_mut().zip(pixel.0) {
            *sum += u64::from(value);
        }
    }
    if opaque < 4 {
        return None;
    }
    let average = |b: &(u64, [u64; 3], u64)| b.1.map(|sum| (sum / b.0) as u8);
    let (bg_index, bg) = bins.iter().enumerate().max_by_key(|(_, b)| b.0 + 4 * b.2)?;
    let background = average(bg);
    let (_, fg) = bins
        .iter()
        .enumerate()
        .filter(|(i, b)| {
            b.0 >= (opaque / 100).max(2) && distance(center(*i), center(bg_index)) >= 62.
        })
        .max_by_key(|(_, b)| b.0 - b.2)?;
    let foreground = average(fg);
    let luma = |rgb: [u8; 3]| {
        let [r, g, b] = rgb.map(|c| {
            let v = f64::from(c) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let a = luma(foreground);
    let b = luma(background);
    Some(Palette {
        foreground,
        background,
        contrast: (a.max(b) + 0.05) / (a.min(b) + 0.05),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(bg: [u8; 3], fg: [u8; 3]) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(30, 20, image::Rgba([bg[0], bg[1], bg[2], 255]));
        for y in 6..14 {
            for x in 5..25 {
                if (x + y) % 3 != 0 {
                    image.put_pixel(x, y, image::Rgba([fg[0], fg[1], fg[2], 255]));
                } else {
                    let blend = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
                    image.put_pixel(
                        x,
                        y,
                        image::Rgba([
                            blend(bg[0], fg[0]),
                            blend(bg[1], fg[1]),
                            blend(bg[2], fg[2]),
                            255,
                        ]),
                    );
                }
            }
        }
        image
    }

    #[test]
    fn estimates_light_text_on_dark_scene() {
        let p = estimate(&sample([20, 30, 40], [240, 230, 220])).unwrap();
        assert!(p.foreground[0] > 220);
        assert!(p.background[0] < 40);
        assert!(p.contrast > 10.0);
    }

    #[test]
    fn estimates_dark_text_on_light_scene() {
        let p = estimate(&sample([230, 225, 210], [20, 25, 35])).unwrap();
        assert!(p.foreground[0] < 40);
        assert!(p.background[0] > 210);
    }

    #[test]
    fn rejects_flat_region() {
        let image = RgbaImage::from_pixel(20, 10, image::Rgba([80, 90, 100, 255]));
        assert!(estimate(&image).is_none());
    }
}

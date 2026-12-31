use super::TargetRect;
use image::RgbaImage;
use std::collections::HashMap;

/// Conservative visual estimates for source lettering inside a PlayRes rectangle.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Appearance {
    pub color_rgb: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_rgb: Option<String>,
    pub bold: bool,
    pub blur: f32,
}

impl Appearance {
    pub(super) fn complementary_tags(&self, font_size: u32) -> String {
        let ink = self.tags_without_weight();
        if let Some(rgb) = self.outline_rgb.as_deref().and_then(parse_rgb) {
            let width = (font_size as f32 / 30.0).clamp(0.6, 5.0);
            format!(
                r"\bord{width:.1}\3c&H{:02X}{:02X}{:02X}&\3a&H00&\shad0{ink}",
                rgb[2], rgb[1], rgb[0]
            )
        } else {
            format!(r"\bord0\shad0{ink}")
        }
    }

    pub(super) fn tags(&self) -> String {
        self.tags_with_weight(true)
    }

    pub(super) fn tags_without_weight(&self) -> String {
        self.tags_with_weight(false)
    }

    fn tags_with_weight(&self, include_weight: bool) -> String {
        let rgb = parse_rgb(&self.color_rgb).unwrap_or([255, 255, 255]);
        let weight = if include_weight {
            format!("\\b{}", u8::from(self.bold))
        } else {
            String::new()
        };
        format!(
            "\\1c&H{:02X}{:02X}{:02X}&{weight}\\blur{:.1}",
            rgb[2], rgb[1], rgb[0], self.blur
        )
    }
}

/// Choose one ink for the full interval. A local loss of contrast can be
/// hidden by the average luminance of a painting, so check both tails.
pub(super) fn complementary<'a>(
    frames: impl Iterator<Item = &'a RgbaImage>,
    size: (u32, u32),
    area: &TargetRect,
) -> Appearance {
    const DARK: &str = "#181512";
    const LIGHT: &str = "#FAF8F4";
    let mut worst_dark = 0;
    let mut worst_light = 0;
    let mut balance = 0i32;
    let mut mid_luma = 0;
    let mut samples = 0;
    for frame in frames {
        let mut dark = 0;
        let mut light = 0;
        for j in 0..12 {
            for i in 0..32 {
                let x = u64::from(area.x * 64 + area.width * (2 * i + 1))
                    * u64::from(frame.width())
                    / u64::from(size.0 * 64);
                let y = u64::from(area.y * 24 + area.height * (2 * j + 1))
                    * u64::from(frame.height())
                    / u64::from(size.1 * 24);
                let [r, g, b, _] = frame.get_pixel(x as u32, y as u32).0;
                let luma = (3 * i32::from(r) + 6 * i32::from(g) + i32::from(b)) / 10;
                dark += i32::from(luma < 108);
                light += i32::from(luma > 144);
                mid_luma += usize::from((96..=160).contains(&luma));
                samples += 1;
                balance += luma - 124;
            }
        }
        worst_dark = worst_dark.max(dark);
        worst_light = worst_light.max(light);
    }
    let (ink, outline, weak) = if balance >= 0 {
        (DARK, LIGHT, worst_dark)
    } else {
        (LIGHT, DARK, worst_light)
    };
    Appearance {
        color_rgb: ink.into(),
        // Add an edge when a meaningful part of the interval sits in the
        // middle range, where neither fixed ink has dependable contrast.
        outline_rgb: (weak * 20 >= 32 * 12 || samples > 0 && mid_luma * 20 >= samples)
            .then(|| outline.into()),
        bold: false,
        blur: 0.4,
    }
}

/// Estimate the source ink color, relative stroke weight, and edge softness.
/// Returns `None` when the target has too little reliable foreground evidence.
pub(super) fn estimate(
    frame: &RgbaImage,
    size: (u32, u32),
    mask: &TargetRect,
    background_rgb: &str,
) -> Option<Appearance> {
    if size.0 == 0 || size.1 == 0 || frame.width() == 0 || frame.height() == 0 {
        return None;
    }
    let background = parse_rgb(background_rgb)?;
    let sx = frame.width() as f64 / size.0 as f64;
    let sy = frame.height() as f64 / size.1 as f64;
    let x0 = ((mask.x as f64 * sx).floor() as u32).min(frame.width());
    let y0 = ((mask.y as f64 * sy).floor() as u32).min(frame.height());
    let x1 = (((mask.x.saturating_add(mask.width)) as f64 * sx).ceil() as u32).min(frame.width());
    let y1 = (((mask.y.saturating_add(mask.height)) as f64 * sy).ceil() as u32).min(frame.height());
    if x1 <= x0 || y1 <= y0 || (x1 - x0) as u64 * (y1 - y0) as u64 > 4_000_000 {
        return None;
    }

    let mut bins: HashMap<[u8; 3], (u32, [u64; 3])> = HashMap::new();
    let mut strong = vec![false; ((x1 - x0) * (y1 - y0)) as usize];
    let mut transition = vec![false; strong.len()];
    let width = (x1 - x0) as usize;
    let mut strong_count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = frame.get_pixel(x, y).0;
            if p[3] < 96 {
                continue;
            }
            let rgb = [p[0], p[1], p[2]];
            let d = distance(rgb, background);
            let i = (y - y0) as usize * width + (x - x0) as usize;
            if d >= 52.0 {
                strong[i] = true;
                strong_count += 1;
                let key = [rgb[0] >> 3, rgb[1] >> 3, rgb[2] >> 3];
                let entry = bins.entry(key).or_insert((0, [0; 3]));
                entry.0 += 1;
                for c in 0..3 {
                    entry.1[c] += rgb[c] as u64;
                }
            } else if d >= 12.0 {
                transition[i] = true;
            }
        }
    }
    if strong_count < 12 {
        return None;
    }
    // Prefer the interior of strokes over the more numerous pale edge pixels.
    let contrast = |key: [u8; 3]| distance(key.map(|v| v * 8 + 4), background);
    let peak = bins
        .iter()
        .filter(|(_, v)| v.0 >= 2)
        .map(|(k, _)| contrast(*k))
        .fold(0.0_f64, f64::max);
    let mut sums = [0u64; 3];
    let mut cluster_count = 0u32;
    for (key, (count, total)) in bins {
        if contrast(key) >= peak * 0.85 {
            cluster_count += count;
            for (sum, v) in sums.iter_mut().zip(total) {
                *sum += v;
            }
        }
    }
    if cluster_count < 6 || strong_count > cluster_count as usize * 30 {
        return None;
    }
    let color = [
        (sums[0] / cluster_count as u64) as u8,
        (sums[1] / cluster_count as u64) as u8,
        (sums[2] / cluster_count as u64) as u8,
    ];
    if distance(color, background) < 70.0 {
        return None;
    }

    let mut perimeter = 0usize;
    for y in 0..(y1 - y0) as usize {
        for x in 0..width {
            let i = y * width + x;
            if strong[i] {
                perimeter += usize::from(x == 0 || !strong[i - 1]);
                perimeter += usize::from(x + 1 == width || !strong[i + 1]);
                perimeter += usize::from(y == 0 || !strong[i - width]);
                perimeter += usize::from(y + 1 == (y1 - y0) as usize || !strong[i + width]);
            }
        }
    }
    if perimeter < 12 {
        return None;
    }
    let physical_stroke = 2.0 * strong_count as f64 / perimeter as f64;
    let playres_stroke = physical_stroke / ((sx + sy) * 0.5);
    let mask_height = mask.height.max(1) as f64;
    let bold = playres_stroke / mask_height > 0.08;

    let edge_count = transition.iter().filter(|p| **p).count();
    let softness = edge_count as f64 / perimeter as f64;
    let playres_softness = softness / ((sx + sy) * 0.5);
    let blur = ((playres_softness * 4.5).round().clamp(0.0, 10.0) / 10.0) as f32;
    Some(Appearance {
        color_rgb: format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]),
        bold,
        outline_rgb: None,
        blur,
    })
}

/// Keep near-identical text in a row consistent despite different glyph shapes.
pub(super) fn harmonize(styles: &mut std::collections::BTreeMap<usize, Appearance>, ids: &[usize]) {
    let mut samples: Vec<_> = ids
        .iter()
        .filter_map(|id| styles.get(id).cloned())
        .collect();
    if samples.len() < 3 {
        return;
    }
    let colors: Vec<_> = samples
        .iter()
        .filter_map(|s| parse_rgb(&s.color_rgb))
        .collect();
    if colors.len() != samples.len()
        || colors
            .iter()
            .any(|a| colors.iter().any(|b| distance(*a, *b) > 48.0))
    {
        return;
    }
    samples.sort_by_key(|s| s.color_rgb.clone());
    let mut median = samples[samples.len() / 2].clone();
    samples.sort_by(|a, b| a.blur.total_cmp(&b.blur));
    median.blur = samples[samples.len() / 2].blur;
    median.bold = samples.iter().filter(|s| s.bold).count() * 2 > samples.len();
    for id in ids {
        if let Some(s) = styles.get_mut(id) {
            *s = median.clone();
        }
    }
}

fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let value = value.strip_prefix('#')?;
    if !value.is_ascii() || value.len() != 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&value[0..2], 16).ok()?,
        u8::from_str_radix(&value[2..4], 16).ok()?,
        u8::from_str_radix(&value[4..6], 16).ok()?,
    ])
}

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let dr = a[0] as f64 - b[0] as f64;
    let dg = a[1] as f64 - b[1] as f64;
    let db = a[2] as f64 - b[2] as f64;
    (dr * dr + dg * dg + db * db).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn scene(color: [u8; 3], thickness: u32, soft: bool) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(120, 80, Rgba([24, 32, 40, 255]));
        for y in 20..60 {
            for x in 30..90 {
                if x < 30 + thickness
                    || x >= 90 - thickness
                    || y < 20 + thickness
                    || y >= 60 - thickness
                {
                    image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
                }
            }
        }
        if soft {
            for y in 19..61 {
                for x in 29..91 {
                    if image.get_pixel(x, y).0 == [24, 32, 40, 255] {
                        image.put_pixel(x, y, Rgba([42, 48, 56, 255]));
                    }
                }
            }
        }
        image
    }
    fn target() -> TargetRect {
        TargetRect {
            x: 30,
            y: 20,
            width: 60,
            height: 40,
        }
    }

    #[test]
    fn complementary_ink_accounts_for_every_sample_and_scales_the_outline() {
        let paper = RgbaImage::from_pixel(120, 80, Rgba([220, 210, 205, 255]));
        let border = RgbaImage::from_pixel(120, 80, Rgba([40, 25, 12, 255]));
        let style =
            |samples: Vec<&RgbaImage>| complementary(samples.into_iter(), (120, 80), &target());
        let plain = style(vec![&paper]);
        assert_eq!(plain.color_rgb, "#181512");
        assert!(plain.complementary_tags(60).contains(r"\bord0\shad0"));
        let dark = style(vec![&border]);
        assert_eq!(dark.color_rgb, "#FAF8F4");
        assert!(dark.outline_rgb.is_none());
        let mut scene = paper.clone();
        for y in 20..60 {
            for x in 60..85 {
                scene.put_pixel(x, y, Rgba([10, 10, 10, 255]));
            }
        }
        let mixed = style(vec![&paper, &paper, &scene]);
        assert_eq!(mixed.color_rgb, plain.color_rgb);
        assert!(
            mixed
                .complementary_tags(60)
                .contains(r"\bord2.0\3c&HF4F8FA&\3a&H00&")
        );
        assert!(mixed.complementary_tags(30).contains(r"\bord1.0"));
        assert_eq!(
            style(vec![&border, &border, &paper]).outline_rgb.as_deref(),
            Some("#181512")
        );
        let gray = RgbaImage::from_pixel(120, 80, Rgba([128, 128, 128, 255]));
        let uncertain = style(vec![&gray]);
        assert!(uncertain.outline_rgb.is_some());
        assert!(uncertain.complementary_tags(60).contains(r"\bord2.0"));
    }

    #[test]
    fn harmonizes_similar_labels_without_recoloring_distinct_ink() {
        let mut styles = std::collections::BTreeMap::new();
        for (id, rgb) in [
            (1, "#383639"),
            (2, "#323233"),
            (3, "#414144"),
            (4, "#FA0000"),
        ] {
            styles.insert(
                id,
                Appearance {
                    color_rgb: rgb.into(),
                    outline_rgb: None,
                    bold: id != 1,
                    blur: id as f32 / 5.0,
                },
            );
        }
        harmonize(&mut styles, &[1, 2, 3, 4]);
        assert_eq!(styles[&4].color_rgb, "#FA0000");
        assert!(!styles[&1].bold);
        harmonize(&mut styles, &[1, 2, 3]);
        assert!(styles[&1].bold);
        assert_eq!(styles[&3].color_rgb, "#383639");
        assert_eq!(styles[&1].blur, 0.4);
    }
    #[test]
    fn finds_robust_ink_palette_and_playres_geometry() {
        let image = scene([239, 218, 173], 3, false);
        let found = estimate(&image, (120, 80), &target(), "#182028").unwrap();
        assert_eq!(found.color_rgb, "#EFDAAD");
        assert!(found.tags().contains("\\1c&HADDAEF&"));
    }
    #[test]
    fn separates_relative_weight_and_soft_edges_conservatively() {
        let thin = estimate(
            &scene([245, 245, 245], 2, false),
            (120, 80),
            &target(),
            "#182028",
        )
        .unwrap();
        let thick = estimate(
            &scene([245, 245, 245], 7, false),
            (120, 80),
            &target(),
            "#182028",
        )
        .unwrap();
        let soft = estimate(
            &scene([245, 245, 245], 3, true),
            (120, 80),
            &target(),
            "#182028",
        )
        .unwrap();
        assert!(!thin.bold);
        assert!(thick.bold);
        assert!(soft.blur > thin.blur);
        assert!(soft.blur <= 2.0);
    }
    #[test]
    fn rejects_low_confidence_and_maps_playres_rectangle() {
        let blank = RgbaImage::from_pixel(120, 80, Rgba([24, 32, 40, 255]));
        assert!(estimate(&blank, (120, 80), &target(), "#182028").is_none());
        let mut image = RgbaImage::from_pixel(240, 160, Rgba([24, 32, 40, 255]));
        for y in 40..120 {
            for x in 60..180 {
                image.put_pixel(x, y, Rgba([230, 210, 180, 255]));
            }
        }
        let mask = TargetRect {
            x: 30,
            y: 20,
            width: 60,
            height: 40,
        };
        assert_eq!(
            estimate(&image, (120, 80), &mask, "#182028")
                .unwrap()
                .color_rgb,
            "#E6D2B4"
        );
        assert!(estimate(&image, (120, 80), &mask, "bad").is_none());
    }
}

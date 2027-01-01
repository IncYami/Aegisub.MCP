//! Conservative layout checks in PlayRes coordinates.
use crate::subtitle::{Document, Result, error};
use crate::typesetting::{PixelRect, TargetRect, alpha_bounds};
use crate::video::frames;
use image::RgbaImage;

pub(super) struct Obstacle {
    pub id: usize,
    pub time: u64,
    bounds: PixelRect,
}

pub(super) fn animated(raw: &str) -> bool {
    [r"\move", r"\t(", r"\fad", r"\k", r"\K"]
        .iter()
        .any(|tag| raw.contains(tag))
}

pub(super) fn is_sign(style: &str, extra: &[String]) -> bool {
    ["SIGN", "SIGNS", "TS", "Typesetting"]
        .into_iter()
        .chain(extra.iter().map(String::as_str))
        .any(|name| !name.trim().is_empty() && style.trim().eq_ignore_ascii_case(name.trim()))
}

pub(super) fn sample(
    doc: &Document,
    selected: usize,
    interval: (u64, u64),
    allowed: &[usize],
    extra_styles: &[String],
    moving: bool,
    draw: &impl Fn(usize, &str, u64) -> Result<RgbaImage>,
) -> Result<Vec<Obstacle>> {
    if allowed
        .iter()
        .any(|&id| id == 0 || id > doc.events.len() || id == selected)
    {
        return Err(error(
            "Use existing IDs other than the selected event in allow_overlap_ids",
        ));
    }
    // A time overlap or a positioning tag alone cannot identify a sign.
    if !is_sign(&doc.events[selected - 1].style, extra_styles) {
        return Ok(vec![]);
    }
    let mut result = vec![];
    let mut count = 0;
    for event in &doc.events {
        if event.id == selected
            || !is_sign(&event.style, extra_styles)
            || allowed.contains(&event.id)
        {
            continue;
        }
        let a = frames::ms(&event.start)?.max(interval.0);
        let b = frames::ms(&event.end)?.min(interval.1);
        if a >= b {
            continue;
        }
        let mut times = vec![a + (b - a) / 2];
        if moving || animated(&event.raw_text) || animated(&doc.events[selected - 1].raw_text) {
            let inset = 40.min((b - a) / 10);
            times.extend([a + inset, b - 1 - inset]);
            times.sort_unstable();
            times.dedup();
        }
        for time in times {
            count += 1;
            if count > 96 {
                return Err(error(
                    "Too many collision samples. Check intentional layers and supply their allow_overlap_ids.",
                ));
            }
            if let Some(bounds) = alpha_bounds(&draw(event.id, &event.raw_text, time)?) {
                result.push(Obstacle {
                    id: event.id,
                    time,
                    bounds,
                });
            }
        }
    }
    Ok(result)
}

pub(super) fn intersects(a: &PixelRect, b: &PixelRect, pad: u32) -> bool {
    a.x < b.x + b.width + pad
        && b.x < a.x + a.width + pad
        && a.y < b.y + b.height + pad
        && b.y < a.y + a.height + pad
}

pub(super) fn hits(b: &PixelRect, obstacles: &[Obstacle], pad: u32) -> Vec<usize> {
    let mut ids = vec![];
    for o in obstacles {
        if intersects(b, &o.bounds, pad) && ids.last() != Some(&o.id) {
            ids.push(o.id);
        }
    }
    ids
}

// The nearest available position touches an obstacle edge on one or both axes.
pub(super) fn relocate(
    b: &PixelRect,
    t: &TargetRect,
    obstacles: &[Obstacle],
    pad: u32,
) -> Option<(i32, i32)> {
    if b.width > t.width || b.height > t.height {
        return None;
    }
    let mut xs = vec![b.x];
    let mut ys = vec![b.y];
    for o in obstacles {
        let r = &o.bounds;
        xs.extend([r.x.saturating_sub(b.width + pad), r.x + r.width + pad]);
        ys.extend([r.y.saturating_sub(b.height + pad), r.y + r.height + pad]);
    }
    let mut best = None;
    for x in xs {
        if x < t.x || x == 0 || x + b.width > t.x + t.width {
            continue;
        }
        for &y in &ys {
            if y < t.y || y == 0 || y + b.height > t.y + t.height {
                continue;
            }
            let dx = x as i32 - b.x as i32;
            let dy = y as i32 - b.y as i32;
            let dist = dx * dx + dy * dy;
            if best.is_some_and(|(d, _, _)| dist >= d) {
                continue;
            }
            let at = PixelRect { x, y, ..*b };
            if obstacles.iter().all(|o| !intersects(&at, &o.bounds, pad)) {
                best = Some((dist, dx, dy));
            }
        }
    }
    best.map(|(_, dx, dy)| (dx, dy))
}

pub(super) fn moving_hits(
    obstacles: &[Obstacle],
    pad: u32,
    mut draw: impl FnMut(u64) -> Result<RgbaImage>,
) -> Result<Vec<usize>> {
    let mut cache = std::collections::BTreeMap::new();
    let mut ids = vec![];
    for o in obstacles {
        if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(o.time) {
            entry.insert(alpha_bounds(&draw(o.time)?));
        }
        if cache[&o.time]
            .as_ref()
            .is_some_and(|b| intersects(b, &o.bounds, pad))
            && ids.last() != Some(&o.id)
        {
            ids.push(o.id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_short_overlaps_after_the_twelfth_event() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("layers.ass");
        let mut data = String::from("[Events]\nFormat: Start, End, Style, Text\n");
        for _ in 0..14 {
            data.push_str("Dialogue: 0:00:00.00,0:00:01.00,SIGN,Single\n");
        }
        data.push_str("Dialogue: 0:00:00.80,0:00:02.00,Signs,{\\move(1,1,3,3)}Late\n");
        std::fs::write(&file, data).unwrap();
        let doc = Document::open(&file).unwrap();
        let draw =
            |_: usize, _: &str, _: u64| Ok(RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])));
        let samples = sample(&doc, 1, (0, 1000), &[], &[], false, &draw).unwrap();
        assert_eq!(samples.len(), 16);
        assert_eq!(
            samples
                .iter()
                .filter(|o| o.id == 15)
                .map(|o| o.time)
                .collect::<Vec<_>>(),
            [820, 900, 979]
        );
        assert!(sample(&doc, 1, (0, 1000), &[1], &[], false, &draw).is_err());
    }
    #[test]
    fn only_sign_styles_reserve_space_in_either_direction() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("styles.ass");
        let mut data = String::from("[Events]\nFormat: Start, End, Style, Text\n");
        for style in [
            "Sign",
            "SIGNS",
            "ts",
            "Typesetting",
            "Default",
            "OP",
            "ED",
            "Dialogue",
            "Labels",
        ] {
            data.push_str(&format!(
                "Dialogue: 0:00:00.00,0:00:01.00,{style},{{\\pos(4,4)}}Line\n"
            ));
        }
        std::fs::write(&file, data).unwrap();
        let doc = Document::open(&file).unwrap();
        let ids = |selected, extra: &[String]| {
            sample(&doc, selected, (0, 1000), &[], extra, false, &|_, _, _| {
                Ok(RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])))
            })
            .unwrap()
            .into_iter()
            .map(|o| o.id)
            .collect::<Vec<_>>()
        };
        assert_eq!(ids(1, &[]), [2, 3, 4]);
        assert!(ids(5, &[]).is_empty());
        assert_eq!(ids(1, &["Labels".into()]), [2, 3, 4, 9]);
    }
    #[test]
    fn moves_only_inside_the_target_and_respects_padding() {
        let b = PixelRect {
            x: 50,
            y: 40,
            width: 40,
            height: 20,
        };
        let t = TargetRect {
            x: 10,
            y: 40,
            width: 120,
            height: 20,
        };
        let obstacles = [Obstacle {
            id: 2,
            time: 50,
            bounds: PixelRect {
                x: 80,
                y: 40,
                width: 45,
                height: 20,
            },
        }];
        assert_eq!(hits(&b, &obstacles, 0), [2]);
        assert_eq!(relocate(&b, &t, &obstacles, 3), Some((-13, 0)));
        assert_eq!(
            relocate(
                &b,
                &TargetRect {
                    x: 50,
                    width: 40,
                    ..t
                },
                &obstacles,
                0
            ),
            None
        );
        let adjacent = PixelRect { x: 40, ..b };
        assert!(hits(&adjacent, &obstacles, 0).is_empty());
        assert_eq!(hits(&adjacent, &obstacles, 1), [2]);
    }
}

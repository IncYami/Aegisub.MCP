use crate::subtitle::Result;
use crate::typesetting::{
    TargetRect,
    mask::{self, adaptive},
    motion,
};
use crate::video::render;
use image::RgbaImage;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Proposal {
    pub raw_text: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<String>,
    pub background_rgb: String,
    pub sample_times_ms: Vec<u64>,
    pub target: TargetRect,
}

pub(in crate::typesetting) struct Request<'a> {
    pub video: &'a str,
    pub offset: i64,
    pub size: (u32, u32),
    pub interval: (u64, u64),
    pub anchor: u64,
    pub source: &'a TargetRect,
    pub motion: Option<&'a motion::Report>,
}

fn drawing(r: &TargetRect, end: (u32, u32), [red, green, blue]: [u8; 3]) -> String {
    let (x, y, w, h) = (r.x, r.y, r.width, r.height);
    let position = if end == (x, y) {
        format!(r"\pos({x},{y})")
    } else {
        format!(r"\move({x},{y},{},{})", end.0, end.1)
    };
    format!(
        r"{{\an7{position}\fscx100\fscy100\frz0\bord0\shad0\blur0\alpha&H00&\1c&H{blue:02X}{green:02X}{red:02X}&\p1}}m 0 0 l {w} 0 {w} {h} 0 {h}{{\p0}}"
    )
}

impl Request<'_> {
    // Fit the top-left corner independently. The lettering tracks its ink center.
    fn path(&self) -> std::result::Result<(TargetRect, (u32, u32)), &'static str> {
        let mut first = self.source.clone();
        let mut last = (first.x, first.y);
        let Some(track) = self.motion else {
            return Ok((first, last));
        };
        if !track.supported {
            return Err("No verified motion is available for the mask.");
        }
        if track.transforming || track.tags.contains("\\frz") {
            return Err("Check rotated or scaled lettering manually.");
        }
        if !track.moving {
            return Ok((first, last));
        }
        let samples = &track.samples;
        let anchor = &samples
            .iter()
            .find(|s| s.time_ms == self.anchor)
            .unwrap()
            .target;
        let axis = |get: fn(&TargetRect) -> u32, length: u32, limit: u32| {
            let a = &samples[0];
            let b = samples.last().unwrap();
            let rate =
                (get(&b.target) as f64 - get(&a.target) as f64) / (b.time_ms - a.time_ms) as f64;
            let delta = |time: u64| rate * (time as f64 - self.anchor as f64);
            if samples.iter().any(|s| {
                (get(&s.target) as f64 - get(anchor) as f64 - delta(s.time_ms)).abs() > 1.0
            }) {
                return Err("The detected rectangle does not move uniformly.");
            }
            let coord = |time| {
                let value = (get(self.source) as f64 + delta(time)).round();
                if value < 0. || value + length as f64 > limit as f64 {
                    return Err("The mask would cross the frame edge.");
                }
                Ok(value as u32)
            };
            Ok((coord(self.interval.0)?, coord(self.interval.1)?))
        };
        (first.x, last.0) = axis(|r| r.x, first.width, self.size.0)?;
        (first.y, last.1) = axis(|r| r.y, first.height, self.size.1)?;
        Ok((first, last))
    }

    pub(in crate::typesetting) fn propose(
        &self,
        image: &RgbaImage,
        cache: &mut std::collections::BTreeMap<u64, RgbaImage>,
    ) -> Result<std::result::Result<Proposal, &'static str>> {
        let (start, end) = self.interval;
        let (mut first, mut last) = match self.path() {
            Ok(p) => p,
            Err(reason) => return Ok(Err(reason)),
        };
        let mut surface = None;
        let (color, target) = match self.motion {
            None => match mask::fit(image, self.source, self.size) {
                Ok((fitted, color)) => {
                    last = (fitted.x, fitted.y);
                    first = fitted.clone();
                    surface = adaptive::candidate(image, &fitted, self.size);
                    (color, fitted)
                }
                Err(reason) => {
                    let Some(model) = adaptive::candidate(image, self.source, self.size) else {
                        return Ok(Err(reason));
                    };
                    let color = model.center;
                    surface = Some(model);
                    (color, self.source.clone())
                }
            },
            Some(_) => match mask::measure(image, self.source, self.size) {
                Ok(color) => (color, self.source.clone()),
                Err(reason) => return Ok(Err(reason)),
            },
        };
        let inset = 50.min((end - start) / 12);
        let mut times = if let Some(track) = self.motion {
            track.samples.iter().map(|s| s.time_ms).collect::<Vec<_>>()
        } else {
            vec![start + inset, self.anchor, end - 1 - inset]
        };
        times.sort_unstable();
        times.dedup();
        for &time in &times {
            if time == self.anchor {
                continue;
            }
            let fraction = (time - start) as f64 / (end - start) as f64;
            let lerp =
                |a: u32, b: u32| (a as f64 + fraction * (b as f64 - a as f64)).round() as u32;
            let rect = TargetRect {
                x: lerp(first.x, last.0),
                y: lerp(first.y, last.1),
                ..first
            };
            // Static regions in one request share the same two extra samples.
            // Release tracked samples as soon as each one has been checked.
            if self.motion.is_some() {
                cache.clear();
            }
            let frame = match cache.entry(time) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(render::render(
                    Some(self.video),
                    None,
                    time,
                    self.offset,
                    image.width(),
                    image.height(),
                )?),
            };
            if surface.is_some() {
                continue;
            }
            // Keep the original border check for unmodified source rectangles.
            let other = match if self.motion.is_some() || &target == self.source {
                mask::measure(frame, &rect, self.size)
            } else {
                mask::verify_fit(frame, &rect, self.size)
            } {
                Ok(c) => c,
                Err(reason) => return Ok(Err(reason)),
            };
            if color.iter().zip(other).any(|(a, b)| a.abs_diff(b) > 5) {
                return Ok(Err("The background color changes across samples."));
            }
        }
        let (raw_text, overlays, kind, color) = if let Some(surface) = surface {
            let others = times
                .iter()
                .filter(|&&time| time != self.anchor)
                .filter_map(|time| cache.get(time));
            let Some(plan) = adaptive::compose(image, others, &target, self.size, surface) else {
                return Ok(Err(
                    "No stable adaptive mask. Check artwork, strokes and background changes.",
                ));
            };
            (plan.raw_text, plan.overlays, plan.kind, plan.surface.center)
        } else {
            (drawing(&first, last, color), vec![], "flat", color)
        };
        let [r, g, b] = color;
        Ok(Ok(Proposal {
            raw_text,
            overlays,
            kind,
            background_rgb: format!("#{r:02X}{g:02X}{b:02X}"),
            sample_times_ms: times,
            target,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_path_keeps_source_offset_and_rejects_transforms() {
        let source = TargetRect {
            x: 20,
            y: 10,
            width: 40,
            height: 16,
        };
        let motion = motion::Report {
            tags: String::new(),
            supported: true,
            warning: None,
            moving: true,
            transforming: false,
            max_error_px: 0.,
            samples: [100, 500, 900]
                .into_iter()
                .map(|time_ms| motion::Sample {
                    time_ms,
                    target: TargetRect {
                        x: 100 + time_ms as u32 / 100,
                        ..source
                    },
                })
                .collect(),
        };
        let mut req = Request {
            video: "",
            offset: 0,
            size: (320, 180),
            interval: (0, 1000),
            anchor: 500,
            source: &source,
            motion: Some(&motion),
        };
        let (a, b) = req.path().unwrap();
        assert_eq!((a.x, a.y, b), (15, 10, (25, 10)));
        let transformed = motion::Report {
            transforming: true,
            tags: String::new(),
            supported: true,
            warning: None,
            moving: true,
            max_error_px: 0.,
            samples: vec![],
        };
        req.motion = Some(&transformed);
        assert!(req.path().is_err());
    }
    #[test]
    fn drawing_uses_local_units_and_ass_color() {
        let r = TargetRect {
            x: 20,
            y: 10,
            width: 40,
            height: 16,
        };
        let raw = drawing(&r, (20, 10), [12, 34, 56]);
        crate::subtitle::ass::events::valid_text_or_drawing(&raw).unwrap();
        crate::subtitle::ass::events::valid_text_or_drawing(&drawing(&r, (30, 10), [0; 3]))
            .unwrap();
        assert!(raw.contains(r"\pos(20,10)"));
        assert!(raw.ends_with(r"\1c&H38220C&\p1}m 0 0 l 40 0 40 16 0 16{\p0}"));
        assert!(drawing(&r, (30, 10), [0; 3]).contains(r"\move(20,10,30,10)"));
    }
}

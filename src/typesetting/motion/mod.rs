use self::fit as motion_fit;
use self::fit::Point;
use crate::subtitle::{Result, error};
use crate::typesetting::TargetRect;
use crate::typesetting::detection::{self, Sign};
use crate::video::render;
mod fit;
pub(super) mod placement;
mod tracking;
use image::RgbaImage;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Report {
    pub tags: String,
    pub supported: bool,
    pub warning: Option<String>,
    pub moving: bool,
    pub transforming: bool,
    pub max_error_px: f64,
    pub samples: Vec<Sample>,
}

#[derive(Debug, Serialize)]
pub struct Sample {
    pub time_ms: u64,
    pub target: TargetRect,
}

fn schedule(start: u64, end: u64, anchor: u64) -> Result<Vec<u64>> {
    let duration = end - start;
    if !(250..=15000).contains(&duration) {
        return Err(error("Track a single shot lasting 250 ms to 15 seconds"));
    }
    let inset = 50.min(duration / 12);
    let mut times: Vec<_> = (0..=6)
        .map(|i| start + inset + i * (duration - 2 * inset) / 6)
        .collect();
    let nearest = times
        .iter()
        .enumerate()
        .min_by_key(|(_, t)| t.abs_diff(anchor))
        .unwrap()
        .0;
    times[nearest] = anchor;
    Ok(times)
}

fn enough_observations(points: &[Point], times: &[u64], start: u64) -> bool {
    if points.len() < 5 || times.len() != 7 {
        return false;
    }
    let observed: Vec<_> = points.iter().map(|p| p.ms + start).collect();
    let indexes: Vec<_> = observed
        .iter()
        .filter_map(|t| times.iter().position(|s| s == t))
        .collect();
    indexes.len() == points.len()
        && indexes.first().is_some_and(|i| *i <= 1)
        && indexes.last().is_some_and(|i| *i >= 5)
        && indexes.windows(2).all(|pair| pair[1] - pair[0] <= 2)
}

fn shifted_target(target: &TargetRect, size: (u32, u32), dx: f64, dy: f64) -> Option<TargetRect> {
    let limit = |v: f64, upper: u32| v.round().clamp(0., f64::from(upper)) as u32;
    let x = limit(f64::from(target.x) + dx, size.0);
    let y = limit(f64::from(target.y) + dy, size.1);
    let right = limit(f64::from(target.x + target.width) + dx, size.0);
    let bottom = limit(f64::from(target.y + target.height) + dy, size.1);
    (x < right && y < bottom).then(|| TargetRect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

// Project the ink onto the sign axes. A rotating box alone would suggest a false zoom.
fn point(frame: &RgbaImage, sign: &Sign, size: (u32, u32), ms: u64) -> Result<Point> {
    let r = &sign.target;
    let sx = size.0 as f64 / frame.width() as f64;
    let sy = size.1 as f64 / frame.height() as f64;
    let angle = sign.angle_clockwise_deg;
    let (sin, cos) = angle.to_radians().sin_cos();
    let rgb = u32::from_str_radix(sign.foreground_rgb.trim_start_matches('#'), 16)
        .map_err(|_| error("Invalid detected color"))?
        .to_be_bytes();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0;
    for y in (r.y as f64 / sy).floor() as u32
        ..(((r.y + r.height) as f64 / sy).ceil() as u32).min(frame.height())
    {
        for x in (r.x as f64 / sx).floor() as u32
            ..(((r.x + r.width) as f64 / sx).ceil() as u32).min(frame.width())
        {
            let pixel = frame.get_pixel(x, y);
            if (0..3).any(|i| pixel[i].abs_diff(rgb[i + 1]) > 36) {
                continue;
            }
            let px = (x as f64 + 0.5) * sx;
            let py = (y as f64 + 0.5) * sy;
            let u = px * cos + py * sin;
            let v = py * cos - px * sin;
            min_x = min_x.min(u);
            max_x = max_x.max(u);
            min_y = min_y.min(v);
            max_y = max_y.max(v);
            count += 1;
        }
    }
    if count < 12 {
        return Err(error(
            "Insufficient matching foreground pixels for tracking",
        ));
    }
    let u = (min_x + max_x) / 2.;
    let v = (min_y + max_y) / 2.;
    Ok(Point {
        ms,
        x: u * cos - v * sin,
        y: u * sin + v * cos,
        width: max_x - min_x + sx,
        height: max_y - min_y + sy,
        angle,
    })
}

pub(super) fn track(
    video: &str,
    offset: i64,
    size: (u32, u32),
    interval: (u64, u64),
    anchor: u64,
    first: &Sign,
    frame: &RgbaImage,
) -> Result<(Report, Vec<RgbaImage>)> {
    let (start, end) = interval;
    if first.score < 0.65 || first.contrast < 1.5 {
        return Err(error("Choose a clearer reference frame for tracking"));
    }
    let times = schedule(start, end, anchor)?;
    let index = times.iter().position(|&t| t == anchor).unwrap();
    let anchor_point = point(frame, first, size, anchor - start)?;
    // Reuse decoded samples for appearance and fallback checks. Keep images out of the MCP result.
    let mut frames = std::collections::BTreeMap::from([(anchor, frame.clone())]);
    let mut observations = vec![(anchor_point, first.target.clone())];
    let mut patch_observations = observations.clone();
    let anchor_center = (
        f64::from(first.target.x) + f64::from(first.target.width) / 2.,
        f64::from(first.target.y) + f64::from(first.target.height) / 2.,
    );
    for direction in [-1isize, 1] {
        let mut prev = first.clone();

        let mut velocity = (0., 0.);
        let mut previous_time = anchor;
        let mut previous_frame_time = anchor;
        let mut patch_center = anchor_center;
        let mut patch_velocity = (0., 0.);
        let mut patch_time = anchor;
        let mut i = index;
        while let Some(next) = i.checked_add_signed(direction).filter(|&j| j < times.len()) {
            i = next;
            let time = times[i];
            if !time
                .checked_add_signed(offset)
                .is_some_and(|v| v <= 2_147_483_647)
            {
                return Err(error("Video time out of range"));
            }
            let image = render::render(
                Some(video),
                None,
                time,
                offset,
                frame.width(),
                frame.height(),
            )?;
            let previous = &frames[&previous_frame_time];
            if tracking::scene_cut(previous, &image) {
                let middle_time =
                    previous_frame_time.min(time) + time.abs_diff(previous_frame_time) / 2;
                let middle = render::render(
                    Some(video),
                    None,
                    middle_time,
                    offset,
                    frame.width(),
                    frame.height(),
                )?;
                if tracking::scene_cut(previous, &middle) || tracking::scene_cut(&middle, &image) {
                    return Err(error(format!(
                        "Possible scene cut near {time} ms. Check the shot boundaries"
                    )));
                }
            }
            frames.insert(time, image);
            let image = &frames[&time];
            previous_frame_time = time;
            let dt = time.abs_diff(patch_time) as f64;
            let predicted_patch = (
                patch_center.0 + patch_velocity.0 * dt,
                patch_center.1 + patch_velocity.1 * dt,
            );
            let width = f64::from(size.0);
            let radius = if patch_time == anchor {
                (width * 0.30 * dt / 1000.).clamp(width * 0.05, width * 0.35)
            } else {
                (width * 0.09 * dt / 1000.).clamp(width * 0.035, width * 0.20)
            };
            if let Some(center) =
                tracking::match_patch(frame, image, size, first, predicted_patch, radius)
            {
                let (dx, dy) = (center.0 - anchor_center.0, center.1 - anchor_center.1);
                if let Some(target) = shifted_target(&first.target, size, dx, dy) {
                    patch_observations.push((
                        Point {
                            ms: time - start,
                            x: anchor_point.x + dx,
                            y: anchor_point.y + dy,
                            ..anchor_point
                        },
                        target,
                    ));
                    patch_velocity = (
                        (center.0 - patch_center.0) / dt,
                        (center.1 - patch_center.1) / dt,
                    );
                    patch_center = center;
                    patch_time = time;
                }
            }
            let candidates = detection::signs(image, size);
            let center = |s: &Sign| {
                (
                    s.target.x as f64 + s.target.width as f64 / 2.,
                    s.target.y as f64 + s.target.height as f64 / 2.,
                )
            };
            let (x, y) = center(&prev);
            let dt = time.abs_diff(previous_time) as f64;
            let predicted = (x + velocity.0 * dt, y + velocity.1 * dt);
            let matched = match tracking::match_sign(&prev, &candidates, predicted) {
                Ok(matched) => matched,
                Err(_) => {
                    // Keep the last confirmed identity and velocity. A later
                    // candidate must still pass the normal identity matcher.
                    continue;
                }
            };
            let sign = &candidates[matched];
            let (nx, ny) = center(sign);
            velocity = ((nx - x) / dt, (ny - y) / dt);
            previous_time = time;
            prev = sign.clone();
            if let Ok(measured) = point(image, sign, size, time - start) {
                observations.push((measured, sign.target.clone()));
            }
        }
    }
    let evaluate = |evidence: &mut Vec<(Point, TargetRect)>, patch: bool| {
        evidence.sort_by_key(|(p, _)| p.ms);
        let points: Vec<_> = evidence.iter().map(|(p, _)| *p).collect();
        let fit_anchor = points
            .iter()
            .position(|p| p.ms == anchor - start)
            .unwrap_or(0);
        if !enough_observations(&points, &times, start) {
            return None;
        }
        if patch {
            let tolerance = (f64::from(size.0) / 400.).clamp(2., 6.);
            motion_fit::fit_translation(&points, end - start, fit_anchor, tolerance).ok()
        } else {
            motion_fit::fit(&points, end - start, fit_anchor).ok()
        }
    };
    let measured = evaluate(&mut observations, false);
    let patch_model = evaluate(&mut patch_observations, true);
    let patch_only = measured.is_none() && patch_model.is_some();
    let model = measured.or(patch_model);
    let evidence = if patch_only || model.is_none() && patch_observations.len() > 1 {
        patch_observations
    } else {
        observations
    };
    let (points, targets): (Vec<_>, Vec<_>) = evidence.into_iter().unzip();
    let samples: Vec<Sample> = points
        .iter()
        .zip(targets)
        .map(|(point, target)| Sample {
            time_ms: start + point.ms,
            target,
        })
        .collect::<Vec<_>>();
    let Some(model) = model else {
        let warning = if enough_observations(&points, &times, start) {
            "Verified samples do not support a consistent linear trajectory for the full interval"
                .into()
        } else {
            format!(
                "{} of 7 samples matched. Coverage is insufficient for full-interval motion",
                points.len()
            )
        };
        return Ok((
            Report {
                tags: String::new(),
                supported: false,
                warning: Some(warning),
                moving: false,
                transforming: false,
                max_error_px: 0.0,
                samples,
            },
            Vec::new(),
        ));
    };
    let matched = samples
        .iter()
        .map(|s| frames.remove(&s.time_ms).expect("tracked frame"))
        .collect();
    Ok((
        Report {
            tags: model.tags,
            supported: true,
            warning: None,
            moving: model.moving,
            transforming: model.transforming,
            max_error_px: model.max_error,
            samples,
        },
        matched,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_target_retains_only_the_visible_area() {
        let target = TargetRect {
            x: 20,
            y: 30,
            width: 60,
            height: 40,
        };
        let visible = shifted_target(&target, (200, 100), -40., 0.).unwrap();
        assert_eq!(
            (visible.x, visible.y, visible.width, visible.height),
            (0, 30, 40, 40)
        );
        assert!(shifted_target(&target, (200, 100), -85., 0.).is_none());
    }

    #[test]
    fn samples_inside_event_and_includes_anchor() {
        for duration in [250, 490, 1000, 15000] {
            for anchor in [125, 126, 125 + duration / 2, 125 + duration - 1] {
                let s = schedule(125, 125 + duration, anchor).unwrap();
                assert_eq!(s.len(), 7);
                assert!(s.windows(2).all(|v| v[0] < v[1]));
                assert!(s.contains(&anchor));
                assert!(s[0] >= 125 && s[6] < 125 + duration);
            }
        }
        assert!(schedule(0, 120, 60).is_err());
    }

    #[test]
    fn partial_tracks_allow_one_edge_sample_and_one_internal_gap() {
        let times = vec![100, 200, 300, 400, 500, 600, 700];
        let point = |ms| Point {
            ms,
            x: 0.,
            y: 0.,
            width: 10.,
            height: 10.,
            angle: 0.,
        };
        let full = times.iter().map(|t| point(*t - 100)).collect::<Vec<_>>();
        assert!(enough_observations(&full, &times, 100));
        assert!(enough_observations(&full[1..], &times, 100));
        assert!(enough_observations(&full[..6], &times, 100));
        assert!(enough_observations(
            &full[..1]
                .iter()
                .chain(full[2..].iter())
                .cloned()
                .collect::<Vec<_>>(),
            &times,
            100
        ));
        assert!(!enough_observations(&full[..4], &times, 100));
    }
}

use super::{
    Result,
    detection::{self, Sign},
    error,
    motion_fit::{self, Point},
    render, tracking,
    typeset::TargetRect,
};
use image::RgbaImage;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Report {
    pub tags: String,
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
) -> Result<Report> {
    let (start, end) = interval;
    if first.score < 0.65 || first.contrast < 1.5 {
        return Err(error("Choose a clearer reference frame for tracking"));
    }
    let times = schedule(start, end, anchor)?;
    let index = times.iter().position(|&t| t == anchor).unwrap();
    let mut observations = vec![(
        point(frame, first, size, anchor - start)?,
        first.target.clone(),
    )];
    for direction in [-1isize, 1] {
        let mut prev = first.clone();
        let mut previous_image = None;
        let mut velocity = (0., 0.);
        let mut previous_time = anchor;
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
            if tracking::scene_cut(previous_image.as_ref().unwrap_or(frame), &image) {
                return Err(error(format!(
                    "Possible scene cut near {time} ms. Check the shot boundaries"
                )));
            }
            let candidates = detection::signs(&image, size);
            let center = |s: &Sign| {
                (
                    s.target.x as f64 + s.target.width as f64 / 2.,
                    s.target.y as f64 + s.target.height as f64 / 2.,
                )
            };
            let (x, y) = center(&prev);
            let dt = time.abs_diff(previous_time) as f64;
            let predicted = (x + velocity.0 * dt, y + velocity.1 * dt);
            let matched = tracking::match_sign(&prev, &candidates, predicted)
                .map_err(|e| error(format!("Tracking stopped at {time} ms. {e}")))?;
            let sign = &candidates[matched];
            let (nx, ny) = center(sign);
            velocity = ((nx - x) / dt, (ny - y) / dt);
            previous_time = time;
            observations.push((
                point(&image, sign, size, time - start)?,
                sign.target.clone(),
            ));
            previous_image = Some(image);
            prev = sign.clone();
        }
    }
    observations.sort_by_key(|(p, _)| p.ms);
    let (points, targets): (Vec<_>, Vec<_>) = observations.into_iter().unzip();
    let model = motion_fit::fit(&points, end - start, index)?;
    let samples = times
        .into_iter()
        .zip(targets)
        .map(|(time_ms, target)| Sample { time_ms, target })
        .collect();
    Ok(Report {
        tags: model.tags,
        moving: model.moving,
        transforming: model.transforming,
        max_error_px: model.max_error,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
}

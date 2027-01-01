#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub ms: u64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub angle: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Motion {
    pub tags: String,
    pub max_error: f64,
    pub moving: bool,
    pub transforming: bool,
}

const POSITION_TOLERANCE: f64 = 1.5;
const ANGLE_TOLERANCE: f64 = 1.0;
const SCALE_TOLERANCE: f64 = 0.03;
const MIN_EXTENT: f64 = 0.01;

#[derive(Clone, Copy)]
struct Line {
    intercept: f64,
    slope: f64,
}

impl Line {
    fn at(self, ms: f64) -> f64 {
        self.intercept + self.slope * ms
    }
}

fn fit_line(points: &[Point], get: impl Fn(&Point) -> f64) -> Line {
    let mean_t = points.iter().map(|p| p.ms as f64).sum::<f64>() / points.len() as f64;
    let mean_v = points.iter().map(&get).sum::<f64>() / points.len() as f64;
    let denominator = points
        .iter()
        .map(|p| (p.ms as f64 - mean_t).powi(2))
        .sum::<f64>();
    let slope = if denominator <= f64::EPSILON {
        0.0
    } else {
        points
            .iter()
            .map(|p| (p.ms as f64 - mean_t) * (get(p) - mean_v))
            .sum::<f64>()
            / denominator
    };
    Line {
        intercept: mean_v - slope * mean_t,
        slope,
    }
}

fn max_residual(points: &[Point], line: Line, get: impl Fn(&Point) -> f64) -> f64 {
    points
        .iter()
        .map(|p| (get(p) - line.at(p.ms as f64)).abs())
        .fold(0.0, f64::max)
}

fn fmt(value: f64) -> String {
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    format!("{value:.2}")
}

fn normalize_angle(mut angle: f64) -> f64 {
    angle %= 360.0;
    if angle > 180.0 {
        angle -= 360.0;
    } else if angle < -180.0 {
        angle += 360.0;
    }
    angle
}

pub(super) fn fit(
    points: &[Point],
    duration: u64,
    anchor: usize,
) -> crate::subtitle::Result<Motion> {
    fit_with_position_tolerance(points, duration, anchor, POSITION_TOLERANCE)
}

/// Image matching measures displacement with raster quantization. Keep the
/// shape constant and allow a small position residual for that measurement.
pub(super) fn fit_translation(
    points: &[Point],
    duration: u64,
    anchor: usize,
    tolerance: f64,
) -> crate::subtitle::Result<Motion> {
    let reference = points
        .get(anchor)
        .ok_or_else(|| crate::subtitle::error("Motion anchor is outside the sample list"))?;
    let fixed: Vec<_> = points
        .iter()
        .map(|point| Point {
            width: reference.width,
            height: reference.height,
            angle: reference.angle,
            ..*point
        })
        .collect();
    fit_with_position_tolerance(&fixed, duration, anchor, tolerance)
}

fn fit_with_position_tolerance(
    points: &[Point],
    duration: u64,
    anchor: usize,
    position_tolerance: f64,
) -> crate::subtitle::Result<Motion> {
    if duration == 0 || points.len() < 2 {
        return Err(crate::subtitle::error(
            "Motion fitting needs a positive duration and at least two points",
        ));
    }
    if anchor >= points.len() {
        return Err(crate::subtitle::error(
            "Motion anchor is outside the sample list",
        ));
    }
    for (index, point) in points.iter().enumerate() {
        if point.ms > duration || (index > 0 && point.ms <= points[index - 1].ms) {
            return Err(crate::subtitle::error(
                "Motion sample times must increase within the event duration",
            ));
        }
        if ![point.x, point.y, point.width, point.height, point.angle]
            .iter()
            .all(|value| value.is_finite())
            || point.width < MIN_EXTENT
            || point.height < MIN_EXTENT
        {
            return Err(crate::subtitle::error(
                "Motion samples contain invalid coordinates, angles, or extents",
            ));
        }
    }

    let anchor_point = points[anchor];
    let xs = fit_line(points, |p| p.x);
    let ys = fit_line(points, |p| p.y);
    let angle0 = anchor_point.angle;
    let unwrapped_angles: Vec<f64> = points
        .iter()
        .map(|p| angle0 + normalize_angle(p.angle - angle0))
        .collect();
    let angle_line = fit_line(
        &points
            .iter()
            .zip(unwrapped_angles.iter())
            .map(|(p, angle)| Point {
                angle: *angle,
                ..*p
            })
            .collect::<Vec<_>>(),
        |p| p.angle,
    );

    // Estimate the reference extents from the entire track. A single rasterized
    // glyph can gain or lose a pixel as its size or subpixel offset changes.
    let width = fit_line(points, |p| p.width).at(anchor_point.ms as f64);
    let height = fit_line(points, |p| p.height).at(anchor_point.ms as f64);
    if width < MIN_EXTENT || height < MIN_EXTENT {
        return Err(crate::subtitle::error("Invalid fitted sign extents"));
    }
    let scale = |p: &Point| (p.width + p.height) / (width + height);
    let zoom = fit_line(points, scale);
    let position_error = max_residual(points, xs, |p| p.x).max(max_residual(points, ys, |p| p.y));
    let angle_error = points
        .iter()
        .zip(unwrapped_angles.iter())
        .map(|(point, angle)| (angle - angle_line.at(point.ms as f64)).abs())
        .fold(0.0, f64::max);
    if position_error > position_tolerance
        || angle_error > ANGLE_TOLERANCE
        || points.iter().any(|p| {
            let ratio = zoom.at(p.ms as f64);
            (p.width - width * ratio).abs() > 1.5 + p.width * SCALE_TOLERANCE
                || (p.height - height * ratio).abs() > 1.5 + p.height * SCALE_TOLERANCE
        })
    {
        return Err(crate::subtitle::error(
            "Samples do not describe consistent linear motion and uniform scale",
        ));
    }
    let start_x = xs.at(0.0);
    let start_y = ys.at(0.0);
    let end_x = xs.at(duration as f64);
    let end_y = ys.at(duration as f64);
    let start_angle = angle_line.at(0.0);
    let end_angle = angle_line.at(duration as f64);
    let from = zoom.at(0.) * 100.;
    let to = zoom.at(duration as f64) * 100.;
    if [
        start_x,
        start_y,
        end_x,
        end_y,
        start_angle,
        end_angle,
        from,
        to,
    ]
    .iter()
    .any(|v| !v.is_finite() || v.abs() > 100_000.)
        || from <= 0.
        || to <= 0.
        || from > 10000.
        || to > 10000.
    {
        return Err(crate::subtitle::error(
            "Extrapolated motion values are outside supported ASS ranges",
        ));
    }
    let moving = (end_x - start_x).hypot(end_y - start_y) > POSITION_TOLERANCE;
    let mut tags = if moving {
        format!(
            "\\move({},{},{},{})",
            fmt(start_x),
            fmt(start_y),
            fmt(end_x),
            fmt(end_y)
        )
    } else {
        format!("\\pos({},{})", fmt(anchor_point.x), fmt(anchor_point.y))
    };
    let mut change = String::new();
    // ASS positive rotation is counterclockwise.
    if (end_angle - start_angle).abs() >= ANGLE_TOLERANCE {
        tags.push_str(&format!("\\frz{}", fmt(-start_angle)));
        change.push_str(&format!("\\frz{}", fmt(-end_angle)));
    } else if angle0.abs() >= 1.0 {
        tags.push_str(&format!("\\frz{}", fmt(-angle0)));
    }
    if (to - from).abs() >= 3.0 {
        tags.push_str(&format!("\\fscx{0}\\fscy{0}", fmt(from)));
        change.push_str(&format!("\\fscx{0}\\fscy{0}", fmt(to)));
    }
    let transforming = !change.is_empty();
    if transforming {
        tags.push_str(&format!("\\t(0,{duration},{change})"));
    }
    Ok(Motion {
        tags,
        max_error: position_error,
        moving,
        transforming,
    })
}

#[cfg(test)]
mod tests {
    use super::{Point, fit};

    fn point(ms: u64, x: f64, y: f64, width: f64, height: f64, angle: f64) -> Point {
        Point {
            ms,
            x,
            y,
            width,
            height,
            angle,
        }
    }

    #[test]
    fn fits_move_and_uniform_transform() {
        let result = fit(
            &[
                point(200, 20.0, 30.0, 40.0, 20.0, 0.0),
                point(600, 60.0, 50.0, 50.0, 25.0, 10.0),
                point(1000, 100.0, 70.0, 60.0, 30.0, 20.0),
            ],
            1200,
            1,
        )
        .expect("linear samples should fit");
        assert_eq!(
            result.tags,
            "\\move(0.00,20.00,120.00,80.00)\\frz5.00\\fscx70.00\\fscy70.00\\t(0,1200,\\frz-25.00\\fscx130.00\\fscy130.00)"
        );
        assert!(result.moving);
        assert!(result.transforming);
    }

    #[test]
    fn suppresses_static_jitter() {
        let result = fit(
            &[
                point(0, 30.0, 40.0, 50.0, 20.0, 0.0),
                point(500, 30.8, 39.5, 50.8, 19.8, 0.8),
                point(1000, 29.7, 40.4, 49.3, 20.2, -0.7),
            ],
            1000,
            0,
        )
        .expect("small measurement jitter should be accepted");
        assert!(!result.moving);
        assert!(!result.transforming);
        assert!(result.tags.starts_with("\\pos("));
        assert!(!result.tags.contains("\\t("));
    }

    #[test]
    fn zoom_uses_the_track_to_reduce_raster_noise() {
        let mut samples: Vec<_> = [
            (173., 30.),
            (190., 34.),
            (206., 37.),
            (222., 42.),
            (238., 44.),
            (255., 46.),
            (272., 50.),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (w, h))| {
            point(
                50 + 200 * i as u64,
                145. + 28. * i as f64,
                127. + 9.5 * i as f64,
                w,
                h,
                0.,
            )
        })
        .collect();
        let motion = fit(&samples, 1300, 3).unwrap();
        assert!(motion.moving && motion.transforming);
        assert!(motion.tags.contains("\\move(") && motion.tags.contains("\\t("));
        samples[4].height *= 1.4;
        assert!(fit(&samples, 1300, 3).is_err());
    }

    #[test]
    fn rejects_nonlinear_paths_and_bad_times() {
        let nonlinear = [
            point(0, 0.0, 0.0, 20.0, 10.0, 0.0),
            point(500, 50.0, 0.0, 20.0, 10.0, 0.0),
            point(1000, 0.0, 0.0, 20.0, 10.0, 0.0),
        ];
        assert!(fit(&nonlinear, 1000, 0).is_err());
        assert!(fit(&nonlinear, 1000, 9).is_err());
        assert!(fit(&[nonlinear[0], nonlinear[0]], 1000, 0).is_err());
    }
}

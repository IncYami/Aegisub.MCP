use super::Report;
use crate::typesetting::TargetRect;

const GAP: u32 = 8;

/// Place a translated subtitle near the tracked sign while retaining its motion.
pub(in crate::typesetting) fn nearby(
    track: &Report,
    size: (u32, u32),
    interval: (u64, u64),
) -> Option<(String, Vec<TargetRect>)> {
    if !track.supported || !track.moving || track.transforming || size.0 == 0 || size.1 == 0 {
        return None;
    }
    let (x1, y1, x2, y2) = parse_move(&track.tags)?;
    if track.samples.is_empty() || interval.1 <= interval.0 {
        return None;
    }

    let height = track
        .samples
        .iter()
        .map(|s| (s.target.height / 2).max(1))
        .min()?;

    // Use one vertical offset for the entire shot. Reject candidates
    // whose clearance would require changing the measured velocity.
    let band = |above: bool| -> Option<(Vec<TargetRect>, f64)> {
        let mut rects = Vec::with_capacity(track.samples.len());
        let mut offsets = Vec::with_capacity(track.samples.len());
        for sample in &track.samples {
            let source = &sample.target;
            let bottom = source.y.checked_add(source.height)?;
            if bottom > size.1
                || source.width == 0
                || source.height == 0
                || source.x.checked_add(source.width)? > size.0
            {
                return None;
            }
            let y = if above {
                source.y.checked_sub(GAP + height)?
            } else {
                bottom.checked_add(GAP)?
            };
            if y.checked_add(height)? > size.1 {
                return None;
            }
            let progress =
                sample.time_ms.checked_sub(interval.0)? as f64 / (interval.1 - interval.0) as f64;
            let anchor_y = y1 + (y2 - y1) * progress;
            offsets.push(f64::from(y) + f64::from(height) / 2. - anchor_y);
            rects.push(TargetRect {
                x: source.x,
                y,
                width: source.width,
                height,
            });
        }
        if !stable(&offsets) {
            return None;
        }
        Some((rects, offsets.iter().sum::<f64>() / offsets.len() as f64))
    };
    let (rects, offset) = band(true).or_else(|| band(false))?;
    let moved_y1 = y1 + offset;
    let moved_y2 = y2 + offset;
    if ![moved_y1, moved_y2]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0 && *v <= f64::from(size.1))
    {
        return None;
    }
    Some((
        format!("\\move({x1:.2},{moved_y1:.2},{x2:.2},{moved_y2:.2})"),
        rects,
    ))
}

fn stable(offsets: &[f64]) -> bool {
    offsets
        .first()
        .is_some_and(|first| offsets.iter().all(|v| (v - first).abs() <= 4.0))
}

fn parse_move(tags: &str) -> Option<(f64, f64, f64, f64)> {
    let mut coords = tags.strip_prefix(r"\move(")?.strip_suffix(')')?.split(',');
    let mut number = || {
        coords
            .next()?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    let values = (number()?, number()?, number()?, number()?);
    coords.next().is_none().then_some(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typesetting::motion::Sample;

    fn report() -> Report {
        Report {
            tags: r"\move(1657.24,900.00,973.93,900.00)".into(),
            supported: true,
            warning: None,
            moving: true,
            transforming: false,
            max_error_px: 0.0,
            samples: vec![
                Sample {
                    time_ms: 0,
                    target: TargetRect {
                        x: 1377,
                        y: 840,
                        width: 538,
                        height: 152,
                    },
                },
                Sample {
                    time_ms: 500,
                    target: TargetRect {
                        x: 1100,
                        y: 840,
                        width: 538,
                        height: 152,
                    },
                },
                Sample {
                    time_ms: 1000,
                    target: TargetRect {
                        x: 800,
                        y: 840,
                        width: 538,
                        height: 152,
                    },
                },
            ],
        }
    }

    #[test]
    fn keeps_x_motion_and_places_half_height_above() {
        let (tags, rects) = nearby(&report(), (1920, 1080), (0, 1000)).unwrap();
        assert_eq!(tags, r"\move(1657.24,794.00,973.93,794.00)");
        assert!(
            rects
                .iter()
                .all(|r| r.height == 76 && r.y == 756 && r.width == 538)
        );
    }

    #[test]
    fn uses_below_when_above_hits_top_edge() {
        let mut track = report();
        for sample in &mut track.samples {
            sample.target.y = 10;
            sample.target.height = 24;
        }
        let (_, rects) = nearby(&track, (1920, 1080), (0, 1000)).unwrap();
        assert!(rects.iter().all(|r| r.y == 42 && r.height == 12));
    }

    #[test]
    fn rejects_transforms_and_vertical_overflow() {
        let mut track = report();
        track.tags.push_str(r"\frz10");
        assert!(nearby(&track, (1920, 1080), (0, 1000)).is_none());
        let mut track = report();
        for sample in &mut track.samples {
            sample.target.y = 990;
        }
        assert!(nearby(&track, (1920, 1000), (0, 1000)).is_none());
    }
}

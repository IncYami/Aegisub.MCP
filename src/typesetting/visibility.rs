use crate::subtitle::{Result, error};
use crate::typesetting::TargetRect;
use image::RgbaImage;
use std::io::Read;

pub(super) fn scores(
    video: &str,
    offset_ms: i64,
    size: (u32, u32),
    target: &TargetRect,
    anchor: u64,
    times: &[u64],
) -> Result<Vec<f64>> {
    if times.is_empty()
        || times.len() > 960
        || !times.contains(&anchor)
        || times.windows(2).any(|w| w[0] >= w[1])
    {
        return Err(error(
            "Supply up to 960 increasing timestamps including the anchor",
        ));
    }
    if size.0 == 0
        || size.1 == 0
        || target.width < 16
        || target.height < 16
        || target.x.saturating_add(target.width) > size.0
        || target.y.saturating_add(target.height) > size.1
    {
        return Err(error("Invalid visibility target or canvas size"));
    }
    let scale = (320.0 / size.0 as f64).min(180.0 / size.1 as f64).min(1.0);
    let work_size = (
        (size.0 as f64 * scale).round().max(1.0) as u32,
        (size.1 as f64 * scale).round().max(1.0) as u32,
    );
    let work_target = TargetRect {
        x: (target.x as f64 * scale).round() as u32,
        y: (target.y as f64 * scale).round() as u32,
        width: (target.width as f64 * scale).round().max(1.0) as u32,
        height: (target.height as f64 * scale).round().max(1.0) as u32,
    };
    let decoded = decode(video, offset_ms, work_size, times)?;

    let mut result = vec![0.; times.len()];
    let anchor_i = times.iter().position(|&t| t == anchor).unwrap();
    let anchor_image = &decoded[anchor_i];
    result[anchor_i] = 1.0;
    let (cx, cy) = center(&work_target);
    for direction in [-1isize, 1] {
        let mut previous_center = (cx, cy);
        let mut velocity = (0.0, 0.0);
        let mut previous_time = anchor;
        let mut i = anchor_i;
        while let Some(next) = i.checked_add_signed(direction).filter(|&j| j < times.len()) {
            i = next;
            let time = times[i];
            let dt = time.abs_diff(previous_time) as f64;
            let predicted = (
                previous_center.0 + velocity.0 * dt,
                previous_center.1 + velocity.1 * dt,
            );
            let radius = (dt * 0.10).clamp(5., 10.);
            let frame = &decoded[i];
            if let Some((center, score)) = match_template(
                anchor_image,
                frame,
                &work_target,
                work_size,
                predicted,
                radius,
            ) {
                result[i] = score;
                velocity = (
                    (center.0 - previous_center.0) / dt,
                    (center.1 - previous_center.1) / dt,
                );
                previous_center = center;
                previous_time = time;
            }
        }
    }
    Ok(result)
}

fn center(target: &TargetRect) -> (f64, f64) {
    (
        target.x as f64 + target.width as f64 / 2.0,
        target.y as f64 + target.height as f64 / 2.0,
    )
}

// Compare local contrast, not just the background color. Normalized
// correlation penalizes an empty panel even if it has the right palette.
fn match_template(
    anchor: &RgbaImage,
    frame: &RgbaImage,
    target: &TargetRect,
    size: (u32, u32),
    predicted: (f64, f64),
    radius: f64,
) -> Option<((f64, f64), f64)> {
    let luma = |im: &RgbaImage, x: u32, y: u32| {
        let [r, g, b, _] = im.get_pixel(x, y).0;
        (r as f64 + 2. * g as f64 + b as f64) * 0.25
    };
    let w = target.width;
    let h = target.height;
    if target.x + w > size.0 || target.y + h > size.1 {
        return None;
    }
    let mut points = Vec::new();
    for j in 0..12 {
        for i in 0..24 {
            let x = (2 * i + 1) * w / 48;
            let y = (2 * j + 1) * h / 24;
            points.push((x, y, luma(anchor, target.x + x, target.y + y)));
        }
    }
    let n = points.len() as f64;
    let mean = points.iter().map(|p| p.2).sum::<f64>() / n;
    let mut variance = 0.;
    for p in &mut points {
        p.2 -= mean;
        variance += p.2 * p.2;
    }
    if variance < 9. * n {
        return None;
    }
    let x0 = (predicted.0 - w as f64 / 2.).round() as i32;
    let y0 = (predicted.1 - h as f64 / 2.).round() as i32;
    let mut best = None;
    let mut quality = 0.0;
    let r = radius.ceil() as i32;
    for dy in -r..=r {
        let y = y0 + dy;
        if y < 0 || y + h as i32 > size.1 as i32 {
            continue;
        }
        for dx in -r..=r {
            let x = x0 + dx;
            if x < 0 || x + w as i32 > size.0 as i32 {
                continue;
            }
            let (mut sum, mut sq, mut dot) = (0., 0., 0.);
            for &(px, py, a) in &points {
                let b = luma(frame, x as u32 + px, y as u32 + py);
                sum += b;
                sq += b * b;
                dot += a * b;
            }
            let var = sq - sum * sum / n;
            if var < 9. * n || (sum / n - mean).abs() > 50. {
                continue;
            }
            let correlation = dot / (variance * var).sqrt();
            let q = correlation - 0.003 * f64::from(dx * dx + dy * dy);
            if correlation >= 0.65 && q > quality {
                quality = q;
                best = Some((
                    (x as f64 + w as f64 / 2., y as f64 + h as f64 / 2.),
                    correlation,
                ));
            }
        }
    }
    best
}
// Decode the contiguous frame sequence once at a small fixed output size.
fn decode(video: &str, offset_ms: i64, size: (u32, u32), times: &[u64]) -> Result<Vec<RgbaImage>> {
    if times.is_empty() {
        return Ok(Vec::new());
    }
    let first = times[0]
        .checked_add_signed(offset_ms)
        .filter(|t| *t <= 2_147_483_647)
        .ok_or_else(|| error("Video timestamp out of range"))?;
    let bytes = (size.0 as usize)
        .checked_mul(size.1 as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| error("Frame dimensions overflow"))?;
    if bytes.saturating_mul(times.len()) > 256 * 1024 * 1024 {
        return Err(error(
            "Visibility sample batch exceeds the 256 MiB frame limit",
        ));
    }
    let mut command = std::process::Command::new("ffmpeg");
    command
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-ss"])
        .arg(format!("{}.{:03}", first / 1000, first % 1000))
        .args(["-protocol_whitelist", "file", "-i"])
        .arg(video)
        .args(["-vf"])
        .arg(format!(
            "scale={}:{}:flags=lanczos,format=rgba",
            size.0, size.1
        ))
        .args(["-frames:v"])
        .arg(times.len().to_string())
        .args([
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|e| error(format!("Cannot run ffmpeg: {e}")))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| error("Cannot read FFmpeg frames"))?;
    let mut frames = Vec::with_capacity(times.len());
    for _ in times {
        let mut data = vec![0; bytes];
        if stdout.read_exact(&mut data).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error("FFmpeg did not return all requested frames"));
        }
        frames.push(
            RgbaImage::from_raw(size.0, size.1, data)
                .ok_or_else(|| error("Invalid decoded frame"))?,
        );
    }
    let status = child.wait().map_err(|e| error(e.to_string()))?;
    if !status.success() {
        return Err(error("FFmpeg visibility decode failed"));
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_chronological_schedule_and_anchor() {
        let r = TargetRect {
            x: 20,
            y: 20,
            width: 40,
            height: 30,
        };
        assert!(scores("missing.mkv", 0, (100, 80), &r, 4, &[1, 2, 3]).is_err());
        assert!(scores("missing.mkv", 0, (100, 80), &r, 2, &[1, 3, 2]).is_err());
    }
    #[test]
    fn center_uses_pixel_edges() {
        let r = TargetRect {
            x: 5,
            y: 7,
            width: 20,
            height: 10,
        };
        assert_eq!(center(&r), (15.0, 12.0));
    }

    #[test]
    fn track_lettering_but_reject_an_empty_panel_of_the_same_color() {
        let r = TargetRect {
            x: 20,
            y: 20,
            width: 48,
            height: 24,
        };
        let blank = RgbaImage::from_pixel(100, 80, image::Rgba([160, 120, 70, 255]));
        let mut a = blank.clone();
        let mut b = blank.clone();
        for x in 20..68 {
            for y in 20..44 {
                if (x * 31 + y * 7) % 13 < 6 {
                    let ink = image::Rgba([100, 60, 10, 255]);
                    a.put_pixel(x, y, ink);
                    b.put_pixel(x + 3, y, ink);
                }
            }
        }
        let locate = |f| match_template(&a, f, &r, (100, 80), center(&r), 5.);
        assert!(locate(&blank).is_none());
        assert!(locate(&b).is_some_and(|(_, score)| score > 0.9));
    }
}

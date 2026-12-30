use super::{Result, error};
use image::RgbaImage;
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const MAX_DIMENSION: u32 = 8192;
const MAX_PIXELS: u64 = 33_554_432;
const TIMEOUT: Duration = Duration::from_secs(30);

fn local_file(path: &str) -> Result<std::path::PathBuf> {
    let p = std::path::absolute(path).map_err(|e| error(e.to_string()))?;
    if !p.is_file() {
        return Err(error("Expected a local media file"));
    }
    Ok(p)
}

pub(super) fn dimensions(video: &str) -> Result<(u32, u32)> {
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,sample_aspect_ratio",
            "-of",
            "json",
        ])
        .arg(local_file(video)?);
    let bytes = run(command, 65536)?;
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| error(e.to_string()))?;
    let stream = &json["streams"][0];
    let read = |k: &str| {
        stream[k]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| error("Cannot determine video dimensions"))
    };
    let (mut w, h) = (read("width")?, read("height")?);
    validate_size(w, h)?;
    if let Some((n, d)) = stream["sample_aspect_ratio"]
        .as_str()
        .and_then(|s| s.split_once(':'))
        && let (Ok(n @ 1..), Ok(d @ 1..)) = (n.parse::<u32>(), d.parse::<u32>())
    {
        w = (w as f64 * n as f64 / d as f64).round() as u32;
    }
    validate_size(w, h)?;
    Ok((w, h))
}

// Use a fixed filter path so user paths never enter the filter expression.
pub(super) fn render(
    video: Option<&str>,
    ass: Option<&str>,
    time_ms: u64,
    offset_ms: i64,
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    validate_size(width, height)?;
    if video.is_none() && ass.is_none() {
        return Err(error("Supply video or ASS"));
    }
    let mut command = Command::new("ffmpeg");
    command.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-filter_threads",
        "1",
    ]);
    if let Some(path) = video {
        let seek = time_ms
            .checked_add_signed(offset_ms)
            .ok_or_else(|| error("Invalid video time"))?;
        command
            .args([
                "-protocol_whitelist",
                "file",
                "-ss",
                &format!("{}.{:03}", seek / 1000, seek % 1000),
                "-noautorotate",
                "-i",
            ])
            .arg(local_file(path)?);
    } else {
        command
            .args(["-f", "lavfi", "-i"])
            .arg(format!("color=c=black@0:s={width}x{height},format=rgba"));
    }
    let mut filter =
        format!("trim=end_frame=1,scale={width}:{height}:flags=lanczos,setsar=1,format=rgba");
    let _workspace = if let Some(content) = ass {
        let dir = tempfile::tempdir().map_err(|e| error(e.to_string()))?;
        std::fs::write(dir.path().join("frame.ass"), content).map_err(|e| error(e.to_string()))?;
        command.current_dir(dir.path());
        filter.push_str(&format!(
            ",settb=1/1000,setpts={time_ms},ass=filename=frame.ass:alpha=1,setpts=0"
        ));
        Some(dir)
    } else {
        None
    };
    command.args([
        "-map",
        "0:v:0",
        "-vf",
        &filter,
        "-frames:v",
        "1",
        "-an",
        "-sn",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "pipe:1",
    ]);
    let len = width as usize * height as usize * 4;
    let bytes = run(command, len)?;
    if bytes.len() != len {
        return Err(error("No complete video frame at the requested time"));
    }
    RgbaImage::from_raw(width, height, bytes).ok_or_else(|| error("Invalid RGBA frame"))
}

fn run(mut command: Command, limit: usize) -> Result<Vec<u8>> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| error(format!("Cannot run ffmpeg/ffprobe: {e}")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| error("Cannot read ffmpeg/ffprobe output"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| error("Cannot read ffmpeg/ffprobe errors"))?;
    let out_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let err_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr
            .take(64 * 1024)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|e| error(format!("Cannot wait for ffmpeg/ffprobe: {e}")))?
        {
            break status;
        }
        if start.elapsed() >= TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error("ffmpeg/ffprobe render timed out after 30 seconds"));
        }
        thread::sleep(Duration::from_millis(20));
    };
    let bytes = out_thread
        .join()
        .map_err(|_| error("Cannot collect ffmpeg/ffprobe output"))?
        .map_err(|e| error(format!("Cannot read ffmpeg/ffprobe output: {e}")))?;
    let stderr = err_thread
        .join()
        .map_err(|_| error("Cannot collect ffmpeg/ffprobe errors"))?
        .map_err(|e| error(format!("Cannot read ffmpeg/ffprobe errors: {e}")))?;
    if bytes.len() > limit {
        return Err(error("Media output exceeds the size limit"));
    }
    if !status.success() {
        return Err(error(format!(
            "ffmpeg/ffprobe render failed: {}",
            String::from_utf8_lossy(&stderr).trim()
        )));
    }
    Ok(bytes)
}
fn validate_size(width: u32, height: u32) -> Result<()> {
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || width as u64 * height as u64 > MAX_PIXELS
    {
        return Err(error(
            "Render dimensions must be nonzero, at most 8192 per side, and at most 33,554,432 pixels",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_size;
    #[test]
    fn validates_render_bounds() {
        assert!(validate_size(1920, 1080).is_ok());
        assert!(validate_size(0, 1).is_err());
        assert!(validate_size(8192, 8192).is_err());
    }
}

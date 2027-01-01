use crate::subtitle::{Result, error};
use image::RgbaImage;
use std::{
    io::Read,
    path::Path,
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

pub(crate) fn dimensions(video: &str) -> Result<(u32, u32)> {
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
    let (bytes, _) = run(command, 65536)?;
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
pub(crate) fn render(
    video: Option<&str>,
    ass: Option<&str>,
    time_ms: u64,
    offset_ms: i64,
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    render_with_fonts(video, ass, time_ms, offset_ms, (width, height), None, false).map(|p| p.0)
}

fn render_with_fonts(
    video: Option<&str>,
    ass: Option<&str>,
    time_ms: u64,
    offset_ms: i64,
    (width, height): (u32, u32),
    fonts: Option<&tempfile::TempDir>,
    trace: bool,
) -> Result<(RgbaImage, Vec<u8>)> {
    validate_size(width, height)?;
    if video.is_none() && ass.is_none() {
        return Err(error("Supply video or ASS"));
    }
    let mut command = Command::new("ffmpeg");
    command.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        if trace { "info" } else { "error" },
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
        let workspace = if fonts.is_none() {
            Some(tempfile::tempdir().map_err(|e| error(e.to_string()))?)
        } else {
            None
        };
        let dir = fonts.or(workspace.as_ref()).unwrap().path();
        std::fs::write(dir.join("frame.ass"), content).map_err(|e| error(e.to_string()))?;
        command.current_dir(dir);
        let fonts_option = if fonts.is_some() {
            ":fontsdir=fonts"
        } else {
            ""
        };
        filter.push_str(&format!(
            ",settb=1/1000,setpts={time_ms},ass=filename=frame.ass{fonts_option}:alpha=1,setpts=0"
        ));
        workspace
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
    let (bytes, log) = run(command, len)?;
    if bytes.len() != len {
        return Err(error("No complete video frame at the requested time"));
    }
    RgbaImage::from_raw(width, height, bytes)
        .map(|img| (img, log))
        .ok_or_else(|| error("Invalid RGBA frame"))
}

/// Holds a private, temporary font directory for a user-selected font collection.
/// Font files are copied once per renderer and are never installed or modified.
pub(crate) struct LocalFonts {
    workspace: Option<tempfile::TempDir>,
}

impl LocalFonts {
    pub(crate) fn new(path: Option<&str>) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self { workspace: None });
        };
        let source = std::path::absolute(path).map_err(|e| error(e.to_string()))?;
        if !source.is_dir() {
            return Err(error("Expected a local fonts directory"));
        }
        let workspace = tempfile::tempdir().map_err(|e| error(e.to_string()))?;
        let font_dir = workspace.path().join("fonts");
        std::fs::create_dir_all(&font_dir).map_err(|e| error(e.to_string()))?;
        let mut files = Vec::new();
        let mut total_size = 0u64;
        for entry in std::fs::read_dir(&source).map_err(|e| error(e.to_string()))? {
            let entry = entry.map_err(|e| error(e.to_string()))?;
            let kind = entry.file_type().map_err(|e| error(e.to_string()))?;
            if !kind.is_file() || !is_font(&entry.path()) {
                continue;
            }
            total_size = total_size
                .checked_add(entry.metadata().map_err(|e| error(e.to_string()))?.len())
                .ok_or_else(|| error("Local fonts directory exceeds the size limit"))?;
            files.push(entry.path());
        }
        if files.is_empty() {
            return Err(error(
                "Fonts directory contains no TTF, OTF, TTC, or OTC files",
            ));
        }
        if files.len() > 256 || total_size > 128 * 1024 * 1024 {
            return Err(error("Local fonts directory exceeds 256 files or 128 MiB"));
        }
        for file in files {
            std::fs::copy(
                &file,
                font_dir.join(
                    file.file_name()
                        .ok_or_else(|| error("Invalid font file name"))?,
                ),
            )
            .map_err(|e| error(format!("Cannot stage local font: {e}")))?;
        }
        Ok(Self {
            workspace: Some(workspace),
        })
    }

    /// Check the actual face reported for this isolated sign before scoring its pixels.
    pub(crate) fn render_verified(
        &self,
        ass: &str,
        time_ms: u64,
        width: u32,
        height: u32,
        variant: &crate::fonts::FontVariant,
    ) -> Result<Option<RgbaImage>> {
        let (image, log) = render_with_fonts(
            None,
            Some(ass),
            time_ms,
            0,
            (width, height),
            self.workspace.as_ref(),
            true,
        )?;
        Ok(matches_face(&String::from_utf8_lossy(&log), &variant.postscript_name).then_some(image))
    }

    pub(crate) fn directory(&self) -> Option<std::path::PathBuf> {
        self.workspace
            .as_ref()
            .map(|workspace| workspace.path().join("fonts"))
    }

    pub(crate) fn render(
        &self,
        video: Option<&str>,
        ass: Option<&str>,
        time_ms: u64,
        offset: i64,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage> {
        render_with_fonts(
            video,
            ass,
            time_ms,
            offset,
            (width, height),
            self.workspace.as_ref(),
            false,
        )
        .map(|p| p.0)
    }
}

fn is_font(path: &Path) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            ["ttf", "otf", "ttc", "otc"]
                .iter()
                .any(|v| ext.eq_ignore_ascii_case(v))
        })
}

// libass reports "request -> file or face, index, PostScript name".
// Fail closed if any glyph falls back, the log is incomplete, or the renderer is silent.
fn matches_face(log: &str, expected: &str) -> bool {
    let mut found = false;
    for line in log.lines() {
        if line.contains("Glyph 0x") && line.contains("not found") {
            return false;
        }
        let Some((_, message)) = line.split_once("fontselect: ") else {
            continue;
        };
        let Some((_, actual)) = message.rsplit_once(" -> ") else {
            return false;
        };
        let Some((_, name)) = actual.rsplit_once(", ") else {
            return false;
        };
        // libass first opens the style face before reading inline overrides.
        if !found && !name.trim().eq_ignore_ascii_case(expected) {
            continue;
        }
        if !name.trim().eq_ignore_ascii_case(expected) {
            return false;
        }
        found = true;
    }
    found
}

fn run(mut command: Command, limit: usize) -> Result<(Vec<u8>, Vec<u8>)> {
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
            .take(256 * 1024 + 1)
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
    if stderr.len() > 256 * 1024 {
        return Err(error("Media diagnostics exceed the size limit"));
    }
    Ok((bytes, stderr))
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
    use super::{is_font, matches_face, validate_size};
    #[test]
    fn verify_postscript_name_and_reject_substitutions() {
        let log = "[ass] fontselect: (Example Medium, 400, 0) -> fonts/a.ttf, 0, Example-Medium";
        assert!(matches_face(log, "Example-Medium"));
        assert!(matches_face(
            &format!("fontselect: (Base, 400, 0) -> Base, 0, Base\n{log}"),
            "Example-Medium"
        ));
        assert!(!matches_face(log, "Example-Regular"));
        assert!(!matches_face("", "Example-Medium"));
        assert!(!matches_face(
            &format!("{log}\nfontselect: (Example, 400, 0) -> Other, 0, Other"),
            "Example-Medium"
        ));
        assert!(!matches_face(
            &format!("{log}\nGlyph 0xC7 not found"),
            "Example-Medium"
        ));
    }
    #[test]
    fn validates_render_bounds() {
        assert!(validate_size(1920, 1080).is_ok());
        assert!(validate_size(0, 1).is_err());
        assert!(validate_size(8192, 8192).is_err());
    }

    #[test]
    fn private_font_directory_is_flat_and_temporary() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("local 'fonts' [01]");
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        let path = dir.to_str();
        std::fs::write(dir.join("nested/ignored.ttf"), b"test").unwrap();
        assert!(super::LocalFonts::new(path).is_err());
        let file = dir.join("A.OTF");
        std::fs::write(&file, b"test").unwrap();
        let fonts = super::LocalFonts::new(path).unwrap();
        let temp = fonts.workspace.as_ref().unwrap().path().to_owned();
        assert!(temp.join("fonts/A.OTF").is_file());
        drop(fonts);
        assert!(!temp.exists());
        assert_eq!(std::fs::read(file).unwrap(), b"test");
    }

    #[test]
    fn accepts_supported_font_extensions_case_insensitively() {
        for name in ["a.ttf", "b.OTF", "c.ttc", "d.otc"] {
            assert!(is_font(std::path::Path::new(name)));
        }
        assert!(!is_font(std::path::Path::new("font.txt")));
    }
}

use super::ass::{hash, is_drawing, strip_blocks};
use super::ass_mutation::{AssEventPatch, AssUpdateResult, update_ass_events};
use super::context::parse_ass_time;
use super::{Document, Result, SubtitleFormat, error, timed_text};
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

#[derive(Debug, Clone)]
pub struct TimingAnalysisOptions {
    pub fps: Option<String>,
    pub frame_times_ms: Vec<f64>,
    pub timecodes_path: Option<String>,
    pub video_path: Option<String>,
    pub scene_threshold: f64,
    pub shot_boundary_frames: Vec<usize>,
    pub shot_boundary_ms: Vec<f64>,
    pub keyframes_path: Option<String>,
    pub video_offset_ms: i64,
    pub start_window_frames: usize,
    pub end_window_frames: usize,
    pub max_gap_frames: usize,
    pub target_gap_frames: usize,
    pub min_duration_ms: u64,
    pub style_filter: Option<Vec<String>>,
    pub include_all_styles: bool,
}

impl Default for TimingAnalysisOptions {
    fn default() -> Self {
        Self {
            fps: None,
            frame_times_ms: Vec::new(),
            timecodes_path: None,
            video_path: None,
            scene_threshold: 0.35,
            shot_boundary_frames: Vec::new(),
            shot_boundary_ms: Vec::new(),
            keyframes_path: None,
            video_offset_ms: 0,
            start_window_frames: 4,
            end_window_frames: 4,
            max_gap_frames: 3,
            target_gap_frames: 0,
            min_duration_ms: 400,
            style_filter: None,
            include_all_styles: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TimingPatch {
    pub id: usize,
    pub start: String,
    pub end: String,
}

#[derive(Debug, Serialize)]
pub struct TimingProposal {
    pub id: usize,
    pub style: String,
    pub visible_text: String,
    pub original_start: String,
    pub original_end: String,
    pub proposed_start: String,
    pub proposed_end: String,
    pub original_start_frame: usize,
    pub original_end_frame: usize,
    pub proposed_start_frame: usize,
    pub proposed_end_frame: usize,
    pub rules_applied: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct TimingSkipped {
    pub id: usize,
    pub style: String,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
pub struct TimingAnalysisResult {
    pub revision: String,
    pub format: &'static str,
    pub timeline_source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyframes_cache_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timecodes_cache_path: Option<String>,
    pub total_events: usize,
    pub analyzed_events: usize,
    pub shot_boundary_count: usize,
    pub proposals: Vec<TimingProposal>,
    pub skipped: Vec<TimingSkipped>,
}

enum FrameTimeline {
    Rational {
        num: u64,
        den: u64,
        fps: f64,
    },
    Float {
        fps: f64,
    },
    Vfr {
        times_us: Vec<i64>,
        tail_frame_us: i64,
    },
}

impl FrameTimeline {
    fn from_fps(spec: &str) -> Result<Self> {
        let trimmed = spec.trim();
        if let Some((num_s, den_s)) = trimmed.split_once('/') {
            let num: u64 = num_s
                .trim()
                .parse()
                .map_err(|_| error(format!("Invalid FPS numerator: {trimmed}")))?;
            let den: u64 = den_s
                .trim()
                .parse()
                .map_err(|_| error(format!("Invalid FPS denominator: {trimmed}")))?;
            if num == 0 || den == 0 {
                return Err(error("FPS numerator and denominator must be positive"));
            }
            Ok(Self::Rational {
                num,
                den,
                fps: num as f64 / den as f64,
            })
        } else {
            let fps: f64 = trimmed
                .parse()
                .map_err(|_| error(format!("Invalid FPS value: {trimmed}")))?;
            if !fps.is_finite() || fps <= 0.0 {
                return Err(error("FPS must be a positive finite number"));
            }
            Ok(Self::Float { fps })
        }
    }

    fn from_times_us(times_us: Vec<i64>) -> Result<Self> {
        if times_us.is_empty() {
            return Err(error("Frame timestamps list cannot be empty"));
        }
        for pair in times_us.windows(2) {
            if pair[1] < pair[0] {
                return Err(error("Frame timestamps must be non-decreasing"));
            }
        }
        let tail_frame_us = if times_us.len() >= 2 {
            let mut diffs: Vec<i64> = times_us
                .windows(2)
                .map(|w| w[1] - w[0])
                .filter(|&d| d > 0)
                .collect();
            if diffs.is_empty() {
                41_708
            } else {
                diffs.sort_unstable();
                diffs[diffs.len() / 2]
            }
        } else {
            41_708
        };
        Ok(Self::Vfr {
            times_us,
            tail_frame_us,
        })
    }

    fn frame_start_us(&self, frame: usize) -> i64 {
        match self {
            Self::Rational { num, den, .. } => {
                let numer = (frame as i128) * (*den as i128) * 1_000_000 + (*num as i128 / 2);
                (numer / (*num as i128)) as i64
            }
            Self::Float { fps } => ((frame as f64) * 1_000_000.0 / *fps).round() as i64,
            Self::Vfr {
                times_us,
                tail_frame_us,
            } => {
                if let Some(&t) = times_us.get(frame) {
                    t
                } else {
                    let extra = (frame - (times_us.len() - 1)) as i64;
                    times_us[times_us.len() - 1] + extra * *tail_frame_us
                }
            }
        }
    }

    fn nearest_frame_boundary(&self, time_us: i64) -> usize {
        if time_us <= 0 {
            return 0;
        }
        match self {
            Self::Rational { fps, .. } | Self::Float { fps } => {
                let approx = ((time_us as f64) * *fps / 1_000_000.0).round().max(0.0) as usize;
                let candidates = [approx.saturating_sub(1), approx, approx + 1];
                *candidates
                    .iter()
                    .min_by_key(|&&f| (self.frame_start_us(f) - time_us).abs())
                    .unwrap_or(&approx)
            }
            Self::Vfr { times_us, .. } => {
                let last = times_us.len() - 1;
                if time_us <= times_us[0] {
                    return 0;
                }
                if time_us >= times_us[last] {
                    let approx_extra = ((time_us - times_us[last]) as f64
                        / self.tail_duration().max(1) as f64)
                        .round()
                        .max(0.0) as usize;
                    let base = last + approx_extra;
                    let candidates = [base.saturating_sub(1), base, base + 1];
                    return *candidates
                        .iter()
                        .min_by_key(|&&f| (self.frame_start_us(f) - time_us).abs())
                        .unwrap_or(&base);
                }
                let idx = times_us.partition_point(|&t| t <= time_us);
                let left = idx.saturating_sub(1);
                let right = idx.min(last);
                if (times_us[left] - time_us).abs() <= (times_us[right] - time_us).abs() {
                    left
                } else {
                    right
                }
            }
        }
    }

    fn tail_duration(&self) -> i64 {
        match self {
            Self::Vfr { tail_frame_us, .. } => *tail_frame_us,
            Self::Rational { fps, .. } | Self::Float { fps } => (1_000_000.0 / *fps).round() as i64,
        }
    }

    /// Returns the first frame index whose presentation timestamp is >= `time_us`.
    /// For libass/Aegisub half-open `[Start, End)`, this gives the exact first
    /// visible frame for `Start` and the exact first hidden frame for `End`.
    fn first_frame_at_or_after(&self, time_us: i64) -> usize {
        if time_us <= 0 {
            return 0;
        }
        match self {
            Self::Rational { fps, .. } | Self::Float { fps } => {
                let mut f = ((time_us as f64) * *fps / 1_000_000.0).floor().max(0.0) as usize;
                while f > 0 && self.frame_start_us(f - 1) >= time_us {
                    f -= 1;
                }
                while self.frame_start_us(f) < time_us {
                    f += 1;
                }
                f
            }
            Self::Vfr { times_us, .. } => {
                let last = times_us.len() - 1;
                if time_us <= times_us[last] {
                    times_us.partition_point(|&t| t < time_us)
                } else {
                    let mut f = last
                        + ((time_us - times_us[last]) as f64 / self.tail_duration().max(1) as f64)
                            .floor()
                            .max(0.0) as usize;
                    while f > 0 && self.frame_start_us(f - 1) >= time_us {
                        f -= 1;
                    }
                    while self.frame_start_us(f) < time_us {
                        f += 1;
                    }
                    f
                }
            }
        }
    }

    /// Returns the midpoint timestamp between `frame - 1` and `frame` so that
    /// centisecond rounding in ASS places `Start`/`End` strictly inside
    /// `(T[frame - 1], T[frame]]`, matching Aegisub's frame boundary convention.
    fn boundary_timestamp_us(&self, frame: usize) -> i64 {
        if frame == 0 {
            return 0;
        }
        (self.frame_start_us(frame - 1) + self.frame_start_us(frame)) / 2
    }
}

fn parse_timecodes_v2(path: &Path) -> Result<Vec<i64>> {
    let content = fs::read_to_string(path).map_err(|e| {
        error(format!(
            "Cannot read timecodes file {}: {e}",
            path.display()
        ))
    })?;
    let mut times_us = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let ms: f64 = trimmed.parse().map_err(|_| {
            error(format!(
                "Invalid timestamp in timecodes file {} at line {}",
                path.display(),
                idx + 1
            ))
        })?;
        if !ms.is_finite() || ms < 0.0 {
            return Err(error(format!(
                "Negative or non-finite timestamp in timecodes file {} at line {}",
                path.display(),
                idx + 1
            )));
        }
        times_us.push((ms * 1000.0).round() as i64);
    }
    if times_us.is_empty() {
        return Err(error("Timecodes file contains no frame timestamps"));
    }
    Ok(times_us)
}

fn parse_keyframes_file(path: &Path) -> Result<Vec<usize>> {
    let content = fs::read_to_string(path).map_err(|e| {
        error(format!(
            "Cannot read keyframes file {}: {e}",
            path.display()
        ))
    })?;
    let mut frames = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.to_ascii_lowercase().starts_with("fps:")
        {
            continue;
        }
        let frame: usize = trimmed.parse().map_err(|_| {
            error(format!(
                "Invalid frame index in keyframes file {} at line {}",
                path.display(),
                idx + 1
            ))
        })?;
        frames.push(frame);
    }
    Ok(frames)
}

fn probe_video_frames(video_path: &Path) -> Result<Vec<i64>> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "frame=best_effort_timestamp_time",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(video_path)
        .output()
        .map_err(|e| {
            error(format!(
                "Cannot run ffprobe ({e}). Install ffmpeg/ffprobe or provide fps, frame_times_ms, or timecodes_path instead"
            ))
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(error(format!("ffprobe failed: {}", stderr.trim())));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut times_us = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("N/A") {
            continue;
        }
        let secs: f64 = trimmed
            .parse()
            .map_err(|_| error(format!("Unexpected ffprobe timestamp: {trimmed}")))?;
        times_us.push((secs * 1_000_000.0).round().max(0.0) as i64);
    }
    if times_us.is_empty() {
        return Err(error("ffprobe returned no video frame timestamps"));
    }
    times_us.sort_unstable();
    let base_us = times_us[0];
    for t in &mut times_us {
        *t -= base_us;
    }
    Ok(times_us)
}

fn detect_video_shots(
    video_path: &Path,
    timeline: &FrameTimeline,
    scene_threshold: f64,
) -> Result<Vec<usize>> {
    let filter = format!("setpts=PTS-STARTPTS,select='gt(scene,{scene_threshold:.4})',showinfo");
    let output = Command::new("ffmpeg")
        .args(["-nostats", "-loglevel", "info", "-i"])
        .arg(video_path)
        .args(["-an", "-sn", "-vf", &filter, "-f", "null", "-"])
        .output()
        .map_err(|e| {
            error(format!(
                "Cannot run ffmpeg ({e}). Install ffmpeg or provide keyframes_path or shot_boundary_frames instead"
            ))
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(error(format!(
            "ffmpeg scene detection failed: {}",
            stderr.trim()
        )));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut frames = Vec::new();
    for line in stderr.lines() {
        if let Some(pts_part) = line.split("pts_time:").nth(1) {
            let num_str = pts_part.split_whitespace().next().unwrap_or("");
            if let Ok(secs) = num_str.parse::<f64>() {
                let us = (secs * 1_000_000.0).round() as i64;
                frames.push(timeline.nearest_frame_boundary(us));
            }
        }
    }
    Ok(frames)
}

struct VideoCacheMeta {
    canonical_path: PathBuf,
    size: u64,
    mtime_ns: u128,
    keyframes_file: PathBuf,
    timecodes_file: PathBuf,
}

fn ensure_keyframes_dir(subtitle_path: &Path) -> Result<PathBuf> {
    let resolved = fs::canonicalize(subtitle_path)
        .map_err(|e| error(format!("Cannot resolve subtitle path: {e}")))?;
    let parent = resolved
        .parent()
        .ok_or_else(|| error("Subtitle path has no parent directory"))?;
    let directory = parent.join(".keyframes");
    match fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(error("Keyframes cache path must be a real directory"));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let metadata = fs::symlink_metadata(&directory)
                    .map_err(|e| error(format!("Cannot inspect keyframes directory: {e}")))?;
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(error("Keyframes cache path must be a real directory"));
                }
            }
            Err(e) => return Err(error(format!("Cannot create keyframes directory: {e}"))),
        },
        Err(e) => return Err(error(format!("Cannot inspect keyframes directory: {e}"))),
    }
    Ok(directory)
}

fn video_cache_meta(subtitle_path: &Path, video_path: &Path) -> Result<VideoCacheMeta> {
    let dir = ensure_keyframes_dir(subtitle_path)?;
    let canonical_path = fs::canonicalize(video_path)
        .map_err(|e| error(format!("Cannot resolve video path: {e}")))?;
    let meta = fs::metadata(&canonical_path)
        .map_err(|e| error(format!("Cannot read video metadata: {e}")))?;
    let size = meta.len();
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stem = canonical_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("video");
    let short_hash = &hash(canonical_path.to_string_lossy().as_bytes())[..8];
    let keyframes_file = dir.join(format!("{stem}.{short_hash}.keyframes.txt"));
    let timecodes_file = dir.join(format!("{stem}.{short_hash}.timecodes.txt"));
    Ok(VideoCacheMeta {
        canonical_path,
        size,
        mtime_ns,
        keyframes_file,
        timecodes_file,
    })
}

fn write_atomic_cache(path: &Path, prefix: &str, content: &str) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| error("Cache path has no parent directory"))?;
    let mut temp = tempfile::Builder::new()
        .prefix(prefix)
        .tempfile_in(dir)
        .map_err(|e| error(format!("Cannot create temporary cache file: {e}")))?;
    temp.write_all(content.as_bytes())
        .map_err(|e| error(format!("Cannot write cache file: {e}")))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| error(format!("Cannot sync cache file: {e}")))?;
    temp.persist(path).map_err(|e| {
        error(format!(
            "Cannot persist cache file {}: {}",
            path.display(),
            e.error
        ))
    })?;
    Ok(())
}

fn load_cached_keyframes(meta: &VideoCacheMeta, scene_threshold: f64) -> Option<Vec<usize>> {
    let content = fs::read_to_string(&meta.keyframes_file).ok()?;
    let expected_size = format!("# video_size: {}", meta.size);
    let expected_mtime = format!("# video_mtime_ns: {}", meta.mtime_ns);
    let expected_thresh = format!("# scene_threshold: {scene_threshold:.4}");
    let mut has_size = false;
    let mut has_mtime = false;
    let mut has_thresh = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == expected_size {
            has_size = true;
        } else if trimmed == expected_mtime {
            has_mtime = true;
        } else if trimmed == expected_thresh {
            has_thresh = true;
        } else if !trimmed.starts_with('#') && !trimmed.is_empty() {
            break;
        }
    }
    if !(has_size && has_mtime && has_thresh) {
        return None;
    }
    parse_keyframes_file(&meta.keyframes_file).ok()
}

fn save_cached_keyframes(
    meta: &VideoCacheMeta,
    scene_threshold: f64,
    frames: &[usize],
) -> Result<()> {
    let mut out = String::new();
    out.push_str("# keyframe format v1\n");
    out.push_str(&format!(
        "# video_path: {}\n",
        meta.canonical_path.display()
    ));
    out.push_str(&format!("# video_size: {}\n", meta.size));
    out.push_str(&format!("# video_mtime_ns: {}\n", meta.mtime_ns));
    out.push_str(&format!("# scene_threshold: {scene_threshold:.4}\n"));
    let unique: BTreeSet<usize> = frames.iter().copied().collect();
    for frame in unique {
        out.push_str(&format!("{frame}\n"));
    }
    write_atomic_cache(&meta.keyframes_file, ".keyframes-", &out)
}

fn load_cached_timecodes(meta: &VideoCacheMeta) -> Option<Vec<i64>> {
    let content = fs::read_to_string(&meta.timecodes_file).ok()?;
    let expected_size = format!("# video_size: {}", meta.size);
    let expected_mtime = format!("# video_mtime_ns: {}", meta.mtime_ns);
    let mut has_size = false;
    let mut has_mtime = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == expected_size {
            has_size = true;
        } else if trimmed == expected_mtime {
            has_mtime = true;
        } else if !trimmed.starts_with('#') && !trimmed.is_empty() {
            break;
        }
    }
    if !(has_size && has_mtime) {
        return None;
    }
    parse_timecodes_v2(&meta.timecodes_file).ok()
}

fn save_cached_timecodes(meta: &VideoCacheMeta, times_us: &[i64]) -> Result<()> {
    let mut out = String::new();
    out.push_str("# timecode format v2\n");
    out.push_str(&format!(
        "# video_path: {}\n",
        meta.canonical_path.display()
    ));
    out.push_str(&format!("# video_size: {}\n", meta.size));
    out.push_str(&format!("# video_mtime_ns: {}\n", meta.mtime_ns));
    for &us in times_us {
        let ms = (us as f64) / 1000.0;
        out.push_str(&format!("{ms:.3}\n"));
    }
    write_atomic_cache(&meta.timecodes_file, ".timecodes-", &out)
}

fn has_karaoke_or_transform(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(end_rel) = raw[i + 1..].find('}')
        {
            let block = &raw[i + 1..i + 1 + end_rel];
            if block.contains("\\t(") || block.contains("\\k") || block.contains("\\K") {
                return true;
            }
            i += end_rel + 2;
            continue;
        }
        i += 1;
    }
    false
}

fn format_ass_time_us(us: i64) -> String {
    let clamped = us.max(0);
    let total_cs = (clamped + 5_000) / 10_000;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

fn format_timed_text_us(us: i64, sep: char) -> String {
    let clamped = us.max(0);
    let total_ms = (clamped + 500) / 1_000;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02}{sep}{ms:03}")
}

fn format_time(format: SubtitleFormat, us: i64) -> String {
    match format {
        SubtitleFormat::Ass => format_ass_time_us(us),
        SubtitleFormat::Srt => format_timed_text_us(us, ','),
        SubtitleFormat::Vtt => format_timed_text_us(us, '.'),
    }
}

fn visible_text(event: &super::Event) -> String {
    match event.format {
        SubtitleFormat::Ass => {
            strip_blocks(&event.raw_text).unwrap_or_else(|| event.raw_text.clone())
        }
        SubtitleFormat::Srt | SubtitleFormat::Vtt => {
            timed_text::plain_visible(&event.raw_text).unwrap_or_else(|| event.raw_text.clone())
        }
    }
}

struct EligibleEvent {
    id: usize,
    style: String,
    visible_text: String,
    orig_start_str: String,
    orig_end_str: String,
    orig_start_us: i64,
    orig_end_us: i64,
    orig_start_frame: usize,
    orig_end_frame: usize,
    proposed_start_frame: usize,
    proposed_end_frame: usize,
    snapped_start: bool,
    snapped_end: bool,
    closed_gap: bool,
}

fn nearest_shot(frame: usize, shots: &BTreeSet<usize>, window: usize) -> Option<usize> {
    let low = frame.saturating_sub(window);
    let high = frame.saturating_add(window);
    shots
        .range(low..=high)
        .min_by_key(|&&b| (b as isize - frame as isize).unsigned_abs())
        .copied()
}

pub fn analyze_timing(path: &str, options: &TimingAnalysisOptions) -> Result<TimingAnalysisResult> {
    if !options.scene_threshold.is_finite()
        || options.scene_threshold <= 0.0
        || options.scene_threshold >= 1.0
    {
        return Err(error("scene_threshold must be between 0.0 and 1.0"));
    }

    let subtitle_path = Path::new(path);
    let doc = Document::open(subtitle_path)?;
    let video_cache = options
        .video_path
        .as_deref()
        .map(|vp| video_cache_meta(subtitle_path, Path::new(vp)))
        .transpose()?;

    let mut timecodes_cache_path = None;
    let (timeline, timeline_source) = if !options.frame_times_ms.is_empty() {
        let times_us = options
            .frame_times_ms
            .iter()
            .map(|&ms| {
                if !ms.is_finite() || ms < 0.0 {
                    Err(error(
                        "frame_times_ms must contain non-negative finite numbers",
                    ))
                } else {
                    Ok((ms * 1000.0).round() as i64)
                }
            })
            .collect::<Result<Vec<_>>>()?;
        (FrameTimeline::from_times_us(times_us)?, "vfr_times")
    } else if let Some(tc_path) = &options.timecodes_path {
        let times_us = parse_timecodes_v2(Path::new(tc_path))?;
        (FrameTimeline::from_times_us(times_us)?, "timecodes_v2")
    } else if let Some(fps) = &options.fps {
        (FrameTimeline::from_fps(fps)?, "cfr")
    } else if let Some(meta) = &video_cache {
        if let Some(cached_times) = load_cached_timecodes(meta) {
            timecodes_cache_path = Some(meta.timecodes_file.display().to_string());
            (
                FrameTimeline::from_times_us(cached_times)?,
                "keyframes_cache_timecodes",
            )
        } else {
            let times_us = probe_video_frames(&meta.canonical_path)?;
            save_cached_timecodes(meta, &times_us)?;
            timecodes_cache_path = Some(meta.timecodes_file.display().to_string());
            (FrameTimeline::from_times_us(times_us)?, "ffprobe")
        }
    } else {
        return Err(error(
            "Timing analysis requires one of: fps, frame_times_ms, timecodes_path, or video_path",
        ));
    };

    let mut keyframes_cache_path = None;
    let mut shots = BTreeSet::new();
    for &f in &options.shot_boundary_frames {
        shots.insert(f);
    }
    for &ms in &options.shot_boundary_ms {
        if !ms.is_finite() || ms < 0.0 {
            return Err(error(
                "shot_boundary_ms must contain non-negative finite numbers",
            ));
        }
        let us = (ms * 1000.0).round() as i64;
        shots.insert(timeline.nearest_frame_boundary(us));
    }
    if let Some(kf_path) = &options.keyframes_path {
        for f in parse_keyframes_file(Path::new(kf_path))? {
            shots.insert(f);
        }
    }
    if shots.is_empty()
        && let Some(meta) = &video_cache
    {
        if let Some(cached_shots) = load_cached_keyframes(meta, options.scene_threshold) {
            keyframes_cache_path = Some(meta.keyframes_file.display().to_string());
            for f in cached_shots {
                shots.insert(f);
            }
        } else {
            let detected =
                detect_video_shots(&meta.canonical_path, &timeline, options.scene_threshold)?;
            save_cached_keyframes(meta, options.scene_threshold, &detected)?;
            keyframes_cache_path = Some(meta.keyframes_file.display().to_string());
            for f in detected {
                shots.insert(f);
            }
        }
    }

    let offset_us = options.video_offset_ms.saturating_mul(1000);
    let min_duration_us = (options.min_duration_ms as i64).saturating_mul(1000);

    let allowed_styles: Option<Vec<String>> =
        if doc.format() != SubtitleFormat::Ass || options.include_all_styles {
            None
        } else if let Some(styles) = &options.style_filter {
            Some(styles.iter().map(|s| s.to_ascii_lowercase()).collect())
        } else {
            Some(vec!["default".to_owned()])
        };

    let mut skipped = Vec::new();
    let mut eligible = Vec::new();

    for event in &doc.events {
        if let Some(allowed) = &allowed_styles
            && !allowed
                .iter()
                .any(|s| s == &event.style.to_ascii_lowercase())
        {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "filtered_style",
            });
            continue;
        }
        if event.format == SubtitleFormat::Ass && is_drawing(&event.raw_text) {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "drawing_event",
            });
            continue;
        }
        if event.format == SubtitleFormat::Ass && has_karaoke_or_transform(&event.raw_text) {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "karaoke_or_transform",
            });
            continue;
        }
        let Some(start_ms) = parse_ass_time(&event.start) else {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "invalid_timing",
            });
            continue;
        };
        let Some(end_ms) = parse_ass_time(&event.end) else {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "invalid_timing",
            });
            continue;
        };
        if end_ms <= start_ms {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "invalid_timing",
            });
            continue;
        }
        let orig_start_us = (start_ms as i64) * 1000;
        let orig_end_us = (end_ms as i64) * 1000;
        let orig_start_frame = timeline.first_frame_at_or_after(orig_start_us - offset_us);
        let orig_end_frame = timeline.first_frame_at_or_after(orig_end_us - offset_us);
        if orig_end_frame <= orig_start_frame {
            skipped.push(TimingSkipped {
                id: event.id,
                style: event.style.clone(),
                reason: "invalid_timing",
            });
            continue;
        }
        eligible.push(EligibleEvent {
            id: event.id,
            style: event.style.clone(),
            visible_text: visible_text(event),
            orig_start_str: event.start.clone(),
            orig_end_str: event.end.clone(),
            orig_start_us,
            orig_end_us,
            orig_start_frame,
            orig_end_frame,
            proposed_start_frame: orig_start_frame,
            proposed_end_frame: orig_end_frame,
            snapped_start: false,
            snapped_end: false,
            closed_gap: false,
        });
    }

    eligible.sort_by_key(|e| (e.orig_start_us, e.orig_end_us, e.id));
    let analyzed_events = eligible.len();

    // Pass 1: Snap start and end to nearby shot boundaries.
    for i in 0..eligible.len() {
        let prev_orig_end = if i > 0 {
            Some(eligible[i - 1].orig_end_frame)
        } else {
            None
        };
        let prev_prop_end = if i > 0 {
            Some(eligible[i - 1].proposed_end_frame)
        } else {
            None
        };
        let next_orig_start = eligible.get(i + 1).map(|e| e.orig_start_frame);

        let cur = &mut eligible[i];
        if let Some(shot_s) =
            nearest_shot(cur.orig_start_frame, &shots, options.start_window_frames)
            && shot_s < cur.proposed_end_frame
        {
            let non_overlapping_with_prev = match (prev_orig_end, prev_prop_end) {
                (Some(poe), Some(ppe)) if cur.orig_start_frame >= poe => shot_s >= ppe,
                _ => true,
            };
            if non_overlapping_with_prev && shot_s != cur.orig_start_frame {
                cur.proposed_start_frame = shot_s;
                cur.snapped_start = true;
            }
        }

        if let Some(shot_e) = nearest_shot(cur.orig_end_frame, &shots, options.end_window_frames)
            && shot_e > cur.proposed_start_frame
        {
            let non_overlapping_with_next = match next_orig_start {
                Some(nos) if cur.orig_end_frame <= nos => shot_e <= nos,
                _ => true,
            };
            if non_overlapping_with_next && shot_e != cur.orig_end_frame {
                cur.proposed_end_frame = shot_e;
                cur.snapped_end = true;
            }
        }
    }

    // Pass 2: Close short gaps between consecutive non-overlapping events.
    if options.max_gap_frames > options.target_gap_frames {
        for i in 0..eligible.len().saturating_sub(1) {
            if eligible[i].snapped_end {
                continue;
            }
            if eligible[i].orig_end_frame > eligible[i + 1].orig_start_frame {
                continue;
            }
            let cur_end = eligible[i].proposed_end_frame;
            let next_start = eligible[i + 1].proposed_start_frame;
            if next_start <= cur_end {
                continue;
            }
            let gap = next_start - cur_end;
            if gap > options.target_gap_frames && gap <= options.max_gap_frames {
                let has_internal_shot = shots.range((cur_end + 1)..next_start).next().is_some();
                if has_internal_shot {
                    continue;
                }
                let target_end = next_start - options.target_gap_frames;
                if target_end > eligible[i].proposed_start_frame && target_end != cur_end {
                    eligible[i].proposed_end_frame = target_end;
                    eligible[i].closed_gap = true;
                }
            }
        }
    }

    // Pass 3: Validate duration, serialize timestamps, and build proposals.
    let format = doc.format();
    let mut proposals = Vec::new();
    for ev in &eligible {
        if !ev.snapped_start && !ev.snapped_end && !ev.closed_gap {
            continue;
        }
        let prop_start_us = timeline.boundary_timestamp_us(ev.proposed_start_frame) + offset_us;
        let prop_end_us = timeline.boundary_timestamp_us(ev.proposed_end_frame) + offset_us;
        if prop_end_us <= prop_start_us {
            skipped.push(TimingSkipped {
                id: ev.id,
                style: ev.style.clone(),
                reason: "invalid_timing",
            });
            continue;
        }
        let orig_dur = ev.orig_end_us - ev.orig_start_us;
        let prop_dur = prop_end_us - prop_start_us;
        if orig_dur >= min_duration_us && prop_dur < min_duration_us {
            skipped.push(TimingSkipped {
                id: ev.id,
                style: ev.style.clone(),
                reason: "below_min_duration",
            });
            continue;
        }

        let proposed_start = format_time(format, prop_start_us);
        let proposed_end = format_time(format, prop_end_us);
        if proposed_start == ev.orig_start_str && proposed_end == ev.orig_end_str {
            continue;
        }

        let mut rules_applied = Vec::new();
        if ev.snapped_start {
            rules_applied.push("snap_start_to_shot");
        }
        if ev.snapped_end {
            rules_applied.push("snap_end_to_shot");
        }
        if ev.closed_gap {
            rules_applied.push("close_short_gap");
        }

        let mut warnings = Vec::new();
        if ev.proposed_end_frame > ev.proposed_start_frame + 1
            && shots
                .range((ev.proposed_start_frame + 1)..ev.proposed_end_frame)
                .next()
                .is_some()
        {
            warnings.push("crosses_shot_boundary");
        }

        proposals.push(TimingProposal {
            id: ev.id,
            style: ev.style.clone(),
            visible_text: ev.visible_text.clone(),
            original_start: ev.orig_start_str.clone(),
            original_end: ev.orig_end_str.clone(),
            proposed_start,
            proposed_end,
            original_start_frame: ev.orig_start_frame,
            original_end_frame: ev.orig_end_frame,
            proposed_start_frame: ev.proposed_start_frame,
            proposed_end_frame: ev.proposed_end_frame,
            rules_applied,
            warnings,
        });
    }

    Ok(TimingAnalysisResult {
        revision: doc.revision,
        format: match format {
            SubtitleFormat::Ass => "ass",
            SubtitleFormat::Srt => "srt",
            SubtitleFormat::Vtt => "vtt",
        },
        timeline_source,
        keyframes_cache_path,
        timecodes_cache_path,
        total_events: doc.events.len(),
        analyzed_events,
        shot_boundary_count: shots.len(),
        proposals,
        skipped,
    })
}

pub fn apply_timing(
    path: &str,
    expected_revision: &str,
    patches: &[TimingPatch],
) -> Result<AssUpdateResult> {
    if patches.is_empty() {
        return Err(error("At least one timing patch is required"));
    }
    let mut seen = HashSet::new();
    let mut ass_patches = Vec::with_capacity(patches.len());
    for patch in patches {
        if !seen.insert(patch.id) {
            return Err(error(format!("Duplicate event ID {}", patch.id)));
        }
        let start_ms = parse_ass_time(&patch.start)
            .ok_or_else(|| error(format!("Invalid Start time for event {}", patch.id)))?;
        let end_ms = parse_ass_time(&patch.end)
            .ok_or_else(|| error(format!("Invalid End time for event {}", patch.id)))?;
        if end_ms <= start_ms {
            return Err(error(format!(
                "End must be after Start for event {}",
                patch.id
            )));
        }
        ass_patches.push(AssEventPatch {
            id: patch.id,
            start: Some(patch.start.clone()),
            end: Some(patch.end.clone()),
            style: None,
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
            raw_text: None,
            allow_escape_changes: false,
        });
    }
    update_ass_events(path, expected_revision, &ass_patches)
}

impl Document {
    fn format(&self) -> SubtitleFormat {
        self.events
            .first()
            .map(|e| e.format)
            .unwrap_or(SubtitleFormat::Ass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subtitle::{AssTemplateOptions, create_ass, insert_events_from_source};
    use std::path::PathBuf;

    #[test]
    fn snaps_22_frame_line_to_24_frame_scene_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let ass_path = dir.path().join("scene.ass");
        let created = create_ass(
            ass_path.to_str().unwrap(),
            &AssTemplateOptions {
                title: "Scene Test".to_owned(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Lato".to_owned(),
                font_size: None,
            },
        )
        .unwrap();

        let timeline = FrameTimeline::from_fps("24000/1001").unwrap();
        // Scene is frames [100, 124) = 24 frames.
        // Line is frames [101, 123) = 22 frames (1 frame late on start, 1 frame early on end).
        let line_start = format_ass_time_us(timeline.boundary_timestamp_us(101));
        let line_end = format_ass_time_us(timeline.boundary_timestamp_us(123));

        let created_events = crate::subtitle::create_ass_events(
            ass_path.to_str().unwrap(),
            &created.revision,
            &[crate::subtitle::NewAssEvent {
                start: line_start,
                end: line_end,
                style: Some("Default".to_owned()),
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
                text: "Test line in 24-frame scene".to_owned(),
            }],
        )
        .unwrap();

        let analysis = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                fps: Some("24000/1001".to_owned()),
                shot_boundary_frames: vec![100, 124],
                start_window_frames: 4,
                end_window_frames: 4,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(analysis.proposals.len(), 1);
        let proposal = &analysis.proposals[0];
        assert_eq!(proposal.original_start_frame, 101);
        assert_eq!(proposal.original_end_frame, 123);
        assert_eq!(proposal.proposed_start_frame, 100);
        assert_eq!(proposal.proposed_end_frame, 124);
        assert_eq!(
            proposal.rules_applied,
            vec!["snap_start_to_shot", "snap_end_to_shot"]
        );

        let _applied = apply_timing(
            ass_path.to_str().unwrap(),
            &created_events.revision,
            &[TimingPatch {
                id: proposal.id,
                start: proposal.proposed_start.clone(),
                end: proposal.proposed_end.clone(),
            }],
        )
        .unwrap();
        let updated_doc = Document::open(&ass_path).unwrap();
        assert_eq!(
            updated_doc.events[0].start,
            format_ass_time_us(timeline.boundary_timestamp_us(100))
        );
        assert_eq!(
            updated_doc.events[0].end,
            format_ass_time_us(timeline.boundary_timestamp_us(124))
        );
    }

    #[test]
    fn closes_short_gaps_and_respects_internal_shot_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let ass_path = dir.path().join("gaps.ass");
        let created = create_ass(
            ass_path.to_str().unwrap(),
            &AssTemplateOptions {
                title: "Gap Test".to_owned(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Lato".to_owned(),
                font_size: None,
            },
        )
        .unwrap();
        let timeline = FrameTimeline::from_fps("24000/1001").unwrap();
        crate::subtitle::create_ass_events(
            ass_path.to_str().unwrap(),
            &created.revision,
            &[
                // Event 1: [10, 30), Event 2: [32, 60) -> 2-frame gap, no shot boundary -> should close!
                crate::subtitle::NewAssEvent {
                    start: format_ass_time_us(timeline.frame_start_us(10)),
                    end: format_ass_time_us(timeline.frame_start_us(30)),
                    style: Some("Default".to_owned()),
                    layer: None,
                    name: None,
                    margin_l: None,
                    margin_r: None,
                    margin_v: None,
                    effect: None,
                    text: "Line 1".to_owned(),
                },
                // Event 2: [32, 60), Event 3: [63, 90) -> 3-frame gap, but shot boundary at 61 -> must NOT close!
                crate::subtitle::NewAssEvent {
                    start: format_ass_time_us(timeline.frame_start_us(32)),
                    end: format_ass_time_us(timeline.frame_start_us(60)),
                    style: Some("Default".to_owned()),
                    layer: None,
                    name: None,
                    margin_l: None,
                    margin_r: None,
                    margin_v: None,
                    effect: None,
                    text: "Line 2".to_owned(),
                },
                crate::subtitle::NewAssEvent {
                    start: format_ass_time_us(timeline.frame_start_us(63)),
                    end: format_ass_time_us(timeline.frame_start_us(90)),
                    style: Some("Default".to_owned()),
                    layer: None,
                    name: None,
                    margin_l: None,
                    margin_r: None,
                    margin_v: None,
                    effect: None,
                    text: "Line 3".to_owned(),
                },
            ],
        )
        .unwrap();

        let analysis = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                fps: Some("24000/1001".to_owned()),
                shot_boundary_frames: vec![61],
                start_window_frames: 1,
                end_window_frames: 0,
                max_gap_frames: 3,
                target_gap_frames: 0,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(analysis.proposals.len(), 1);
        assert_eq!(analysis.proposals[0].id, 1);
        assert_eq!(analysis.proposals[0].proposed_end_frame, 32);
        assert_eq!(analysis.proposals[0].rules_applied, vec!["close_short_gap"]);
    }

    #[test]
    fn skips_karaoke_transforms_drawings_and_non_default_styles() {
        let dir = tempfile::tempdir().unwrap();
        let ass_path = dir.path().join("skips.ass");
        let content = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1\nStyle: Sign,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:03.00,Default,,0,0,0,,{\\k50}Ka{\\k50}ra\nDialogue: 0,0:00:04.00,0:00:06.00,Default,,0,0,0,,{\\p1}m 0 0 l 10 10{\\p0}\nDialogue: 0,0:00:07.00,0:00:09.00,Sign,,0,0,0,,Signboard\n";
        fs::write(&ass_path, content).unwrap();

        let analysis = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                fps: Some("24".to_owned()),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(analysis.analyzed_events, 0);
        assert_eq!(analysis.skipped.len(), 3);
        assert_eq!(analysis.skipped[0].reason, "karaoke_or_transform");
        assert_eq!(analysis.skipped[1].reason, "drawing_event");
        assert_eq!(analysis.skipped[2].reason, "filtered_style");
    }

    #[test]
    fn analyzes_vfr_timecodes_and_keyframes_files() {
        let dir = tempfile::tempdir().unwrap();
        let tc_path = dir.path().join("timecodes.txt");
        let kf_path = dir.path().join("keyframes.txt");
        let ass_path = dir.path().join("vfr.ass");

        // 10 frames at 50ms each: 0, 50, 100, ..., 450, then 100ms each: 550, 650, ...
        let mut tc = String::from("# timecode format v2\n");
        for i in 0..10 {
            tc.push_str(&format!("{}\n", i * 50));
        }
        for i in 0..10 {
            tc.push_str(&format!("{}\n", 500 + i * 100));
        }
        fs::write(&tc_path, tc).unwrap();
        fs::write(&kf_path, "# keyframe format v1\nFPS: 23.976\n2\n12\n").unwrap();

        let created = create_ass(
            ass_path.to_str().unwrap(),
            &AssTemplateOptions {
                title: "VFR Test".to_owned(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Lato".to_owned(),
                font_size: None,
            },
        )
        .unwrap();
        crate::subtitle::create_ass_events(
            ass_path.to_str().unwrap(),
            &created.revision,
            &[crate::subtitle::NewAssEvent {
                start: "0:00:00.15".to_owned(), // frame 3 (150ms), 1 frame after keyframe 2 (100ms)
                end: "0:00:00.60".to_owned(), // frame 11 (600ms), 1 frame before keyframe 12 (700ms)
                style: Some("Default".to_owned()),
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
                text: "VFR line".to_owned(),
            }],
        )
        .unwrap();

        let analysis = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                timecodes_path: Some(tc_path.to_str().unwrap().to_owned()),
                keyframes_path: Some(kf_path.to_str().unwrap().to_owned()),
                start_window_frames: 2,
                end_window_frames: 2,
                min_duration_ms: 200,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(analysis.timeline_source, "timecodes_v2");
        assert_eq!(analysis.shot_boundary_count, 2);
        assert_eq!(analysis.proposals.len(), 1);
        assert_eq!(analysis.proposals[0].proposed_start_frame, 2);
        assert_eq!(analysis.proposals[0].proposed_end_frame, 12);
        assert_eq!(analysis.proposals[0].proposed_start, "0:00:00.08");
        assert_eq!(analysis.proposals[0].proposed_end, "0:00:00.65");
    }

    #[test]
    fn analyzes_netflix_srt_fixture_for_2_frame_gaps() {
        let srt_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("【推しの子】.S03E25.入れ込み.WEBRip.Netflix.ja[cc].srt");
        if !srt_path.exists() {
            return;
        }
        let analysis = analyze_timing(
            srt_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                fps: Some("24000/1001".to_owned()),
                max_gap_frames: 3,
                target_gap_frames: 0,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(analysis.format, "srt");
        assert!(analysis.total_events > 100);
        // Cues 3 -> 4 (00:00:15,598 -> 00:00:15,682) and 5 -> 6 (00:00:20,311 -> 00:00:20,395) have 2-frame gaps!
        assert!(
            analysis
                .proposals
                .iter()
                .any(|p| p.id == 3 && p.rules_applied == vec!["close_short_gap"])
        );
        assert!(
            analysis
                .proposals
                .iter()
                .any(|p| p.id == 5 && p.rules_applied == vec!["close_short_gap"])
        );

        // Also verify importing cues 3 and 4 into a new ASS and applying the timing proposal works atomically.
        let dir = tempfile::tempdir().unwrap();
        let ass_path = dir.path().join("imported.ass");
        let created = create_ass(
            ass_path.to_str().unwrap(),
            &AssTemplateOptions {
                title: "Oshi no Ko".to_owned(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Lato".to_owned(),
                font_size: None,
            },
        )
        .unwrap();
        let inserted = insert_events_from_source(
            ass_path.to_str().unwrap(),
            &created.revision,
            srt_path.to_str().unwrap(),
            &[3, 4],
        )
        .unwrap();
        let ass_analysis = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                fps: Some("24000/1001".to_owned()),
                max_gap_frames: 3,
                target_gap_frames: 0,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(ass_analysis.proposals.len(), 1);
        let p = &ass_analysis.proposals[0];
        let _applied = apply_timing(
            ass_path.to_str().unwrap(),
            &inserted.revision,
            &[TimingPatch {
                id: p.id,
                start: p.proposed_start.clone(),
                end: p.proposed_end.clone(),
            }],
        )
        .unwrap();
        let updated_doc = Document::open(&ass_path).unwrap();
        assert_eq!(updated_doc.events[0].end, "0:00:15.66");
    }

    #[test]
    fn uses_sibling_keyframes_cache_for_video_without_probing() {
        let dir = tempfile::tempdir().unwrap();
        let ass_path = dir.path().join("episode.ass");
        let video_path = dir.path().join("episode.m2ts");
        fs::write(&video_path, b"dummy video bytes").unwrap();

        let created = create_ass(
            ass_path.to_str().unwrap(),
            &AssTemplateOptions {
                title: "Cache Test".to_owned(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Lato".to_owned(),
                font_size: None,
            },
        )
        .unwrap();
        let timeline = FrameTimeline::from_fps("24000/1001").unwrap();
        crate::subtitle::create_ass_events(
            ass_path.to_str().unwrap(),
            &created.revision,
            &[crate::subtitle::NewAssEvent {
                start: format_ass_time_us(timeline.boundary_timestamp_us(101)),
                end: format_ass_time_us(timeline.boundary_timestamp_us(123)),
                text: "Cached scene line".to_owned(),
                style: None,
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
            }],
        )
        .unwrap();

        let meta = video_cache_meta(&ass_path, &video_path).unwrap();
        let mut times_us = Vec::with_capacity(200);
        for f in 0..200 {
            times_us.push(timeline.frame_start_us(f));
        }
        save_cached_timecodes(&meta, &times_us).unwrap();
        save_cached_keyframes(&meta, 0.35, &[100, 124]).unwrap();

        let result = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                video_path: Some(video_path.to_str().unwrap().to_owned()),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.timeline_source, "keyframes_cache_timecodes");
        assert_eq!(
            result.keyframes_cache_path.as_deref(),
            Some(meta.keyframes_file.to_str().unwrap())
        );
        assert_eq!(
            result.timecodes_cache_path.as_deref(),
            Some(meta.timecodes_file.to_str().unwrap())
        );
        assert_eq!(result.proposals.len(), 1);
        assert_eq!(result.proposals[0].proposed_start_frame, 100);
        assert_eq!(result.proposals[0].proposed_end_frame, 124);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_keyframes_directory() {
        let dir = tempfile::tempdir().unwrap();
        let ass_path = dir.path().join("episode.ass");
        let video_path = dir.path().join("episode.m2ts");
        let target_dir = dir.path().join("real_target");
        fs::create_dir(&target_dir).unwrap();
        fs::write(&video_path, b"dummy video").unwrap();
        std::os::unix::fs::symlink(&target_dir, dir.path().join(".keyframes")).unwrap();

        create_ass(
            ass_path.to_str().unwrap(),
            &AssTemplateOptions {
                title: "Symlink Test".to_owned(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Lato".to_owned(),
                font_size: None,
            },
        )
        .unwrap();

        let err = analyze_timing(
            ass_path.to_str().unwrap(),
            &TimingAnalysisOptions {
                video_path: Some(video_path.to_str().unwrap().to_owned()),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("real directory"));
    }
}

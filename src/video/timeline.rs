use crate::subtitle::{Result, ass::hash, error};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::UNIX_EPOCH,
};

pub(crate) enum FrameTimeline {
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
    pub(crate) fn from_fps(spec: &str) -> Result<Self> {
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

    pub(crate) fn from_times_us(times_us: Vec<i64>) -> Result<Self> {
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

    pub(crate) fn frame_start_us(&self, frame: usize) -> i64 {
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

    pub(crate) fn nearest_frame_boundary(&self, time_us: i64) -> usize {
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
    pub(crate) fn first_frame_at_or_after(&self, time_us: i64) -> usize {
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
    pub(crate) fn boundary_timestamp_us(&self, frame: usize) -> i64 {
        if frame == 0 {
            return 0;
        }
        (self.frame_start_us(frame - 1) + self.frame_start_us(frame)) / 2
    }
}

/// A cached video frame timeline and its detected scene boundaries.
pub(crate) struct VideoTimeline {
    timeline: FrameTimeline,
    frame_count: usize,
    scene_boundaries: Vec<usize>,
    cache_hit: bool,
}

impl VideoTimeline {
    /// Load the sibling cache or generate missing frame timestamps and scene boundaries.
    pub(crate) fn load(ass_path: &Path, video_path: &Path) -> Result<Self> {
        const SCENE_THRESHOLD: f64 = 0.35;
        let meta = video_cache_meta(ass_path, video_path)?;
        let (times_us, times_hit) = meta.times()?;
        let frame_count = times_us.len();
        let timeline = FrameTimeline::from_times_us(times_us)?;
        let (scene_boundaries, cuts_hit) = meta.shots(&timeline, SCENE_THRESHOLD)?;
        Ok(Self {
            timeline,
            frame_count,
            scene_boundaries,
            cache_hit: times_hit && cuts_hit,
        })
    }

    /// Return the first frame with a presentation timestamp at or after `time_us`.
    pub(crate) fn first_frame_at_or_after(&self, time_us: i64) -> usize {
        self.timeline.first_frame_at_or_after(time_us)
    }

    /// Return the presentation timestamp for a frame index.
    pub(crate) fn timestamp_us(&self, frame: usize) -> i64 {
        self.timeline.frame_start_us(frame)
    }

    /// Return the number of decoded video frames represented by the timeline.
    pub(crate) fn frame_count(&self) -> usize {
        self.frame_count
    }

    /// Return whether both timecodes and scene boundaries came from cache.
    pub(crate) fn cache_hit(&self) -> bool {
        self.cache_hit
    }

    /// Return detected scene boundaries as frame indices.
    pub(crate) fn scene_boundaries(&self) -> &[usize] {
        &self.scene_boundaries
    }
}

pub(crate) fn parse_timecodes_v2(path: &Path) -> Result<Vec<i64>> {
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

pub(crate) fn parse_keyframes_file(path: &Path) -> Result<Vec<usize>> {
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

pub(crate) fn probe_video_frames(video_path: &Path) -> Result<Vec<i64>> {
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

pub(crate) fn detect_video_shots(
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

pub(crate) struct VideoCacheMeta {
    pub(crate) canonical_path: PathBuf,
    size: u64,
    mtime_ns: u128,
    pub(crate) keyframes_file: PathBuf,
    pub(crate) timecodes_file: PathBuf,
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

impl VideoCacheMeta {
    pub(crate) fn times(&self) -> Result<(Vec<i64>, bool)> {
        if let Some(times) = load_cached_timecodes(self) {
            return Ok((times, true));
        }
        let times = probe_video_frames(&self.canonical_path)?;
        save_cached_timecodes(self, &times)?;
        Ok((times, false))
    }

    pub(crate) fn shots(
        &self,
        timeline: &FrameTimeline,
        threshold: f64,
    ) -> Result<(Vec<usize>, bool)> {
        if let Some(frames) = load_cached_keyframes(self, threshold) {
            return Ok((frames, true));
        }
        let mut frames = detect_video_shots(&self.canonical_path, timeline, threshold)?;
        frames.sort_unstable();
        frames.dedup();
        save_cached_keyframes(self, threshold, &frames)?;
        Ok((frames, false))
    }
}
pub(crate) fn video_cache_meta(subtitle_path: &Path, video_path: &Path) -> Result<VideoCacheMeta> {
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

pub(crate) fn load_cached_keyframes(
    meta: &VideoCacheMeta,
    scene_threshold: f64,
) -> Option<Vec<usize>> {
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

pub(crate) fn save_cached_keyframes(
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

pub(crate) fn load_cached_timecodes(meta: &VideoCacheMeta) -> Option<Vec<i64>> {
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

pub(crate) fn save_cached_timecodes(meta: &VideoCacheMeta, times_us: &[i64]) -> Result<()> {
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

#[cfg(test)]
mod tests {
    use super::{FrameTimeline, VideoTimeline};

    #[test]
    fn video_timeline_exposes_frame_indices_timestamps_and_boundaries() {
        let timeline = VideoTimeline {
            timeline: FrameTimeline::from_times_us(vec![0, 40_000, 83_000]).unwrap(),
            frame_count: 3,
            scene_boundaries: vec![0, 2],
            cache_hit: true,
        };

        assert_eq!(timeline.first_frame_at_or_after(41_000), 2);
        assert_eq!(timeline.timestamp_us(1), 40_000);
        assert_eq!(timeline.timestamp_us(timeline.frame_count()), 126_000);
        assert_eq!(timeline.frame_count(), 3);
        assert_eq!(timeline.scene_boundaries(), &[0, 2]);
        assert!(timeline.cache_hit());
    }
}

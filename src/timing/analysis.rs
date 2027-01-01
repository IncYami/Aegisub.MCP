use super::{
    TimingAnalysisOptions, TimingAnalysisResult, TimingProposal, TimingSkipped, keyframes::*,
};
use crate::subtitle::{
    Document, Event, Result, SubtitleFormat,
    ass::{is_drawing, strip_blocks},
    context::parse_ass_time,
    error, timed_text,
};
use std::{collections::BTreeSet, path::Path};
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

pub(super) fn format_ass_time_us(us: i64) -> String {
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

fn visible_text(event: &Event) -> String {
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

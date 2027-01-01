//! Read-only timing proposals for a single confirmed sign.
use super::*;
use crate::{
    subtitle::Event,
    timing::{TimingPatch, format_ass_time_us},
    video::timeline::VideoTimeline,
};
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Report {
    start_frame: usize,
    end_frame_exclusive: usize,
    shot_start_frame: usize,
    shot_end_frame_exclusive: usize,
    single_shot: bool,
    cache_hit: bool,
    sampled_frames: usize,
    matched_frames: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    proposed_start_frame: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proposed_end_frame_exclusive: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) patch: Option<TimingPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) warning: Option<&'static str>,
}

pub(super) fn validate(a: &TypesettingArgs, event: &Event, duration: u64) -> Result<()> {
    if a.generate_mask
        || a.video_path.is_none()
        || a.batch.is_some()
        || a.complementary
        || a.target.is_some()
        || a.region_ids.is_some()
        || !a.group_targets.is_empty()
        || matches!(a.mode, TypesettingMode::Adapt)
        || !collision::is_sign(&event.style, &a.sign_styles)
        || event.style.trim().eq_ignore_ascii_case("Default")
        || crate::subtitle::ass::is_drawing(&event.raw_text)
        || collision::animated(&event.raw_text)
    {
        return Err(error(
            "Use temporal with one non-animated SIGN, video_path and a detected region",
        ));
    }
    if !(250..=15000).contains(&duration) {
        return Err(error("Check one sign lasting 250 ms to 15 seconds"));
    }
    Ok(())
}

// Keep the original revision for the final on-disk check. Reparse all byte
// ranges because a time replacement can change the length of an ASS line.
pub(super) fn preview(
    doc: &Document,
    line: &ass_lines::AssLine,
    p: &TimingPatch,
) -> Result<Document> {
    let mut content = doc.content.clone();
    let mut edits = Vec::new();
    for (field, value) in [("Start", &p.start), ("End", &p.end)] {
        let index = line
            .index(field)
            .ok_or_else(|| error("Missing timing field"))?;
        edits.push((line.value_ranges[index].clone(), value));
    }
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    for (range, value) in edits {
        content.replace_range(range, value);
    }
    Document::parse_ass(content, doc.revision.clone())
}

fn shot(cuts: &[usize], n: usize, anchor: usize) -> (usize, usize) {
    let i = cuts.partition_point(|&c| c <= anchor);
    (
        cuts[..i].last().copied().unwrap_or(0),
        cuts.get(i).copied().unwrap_or(n).min(n),
    )
}

// Reject disjoint runs. Short internal gaps may be foreground occlusions.
// Require three clear frames on both sides of a proposed trim.
fn visible(scores: &[f64], anchor: usize) -> Option<(usize, usize)> {
    let hit = |s: &f64| *s >= 0.65;
    let a = scores.iter().position(hit)?;
    let b = scores.iter().rposition(hit)? + 1;
    if b - a < 6
        || !(a..b).contains(&anchor)
        || !scores[a..a + 3].iter().all(hit)
        || !scores[b - 3..b].iter().all(hit)
        || scores[a..b].windows(4).any(|w| w.iter().all(|x| !hit(x)))
        || scores[a..b].iter().filter(|x| hit(x)).count() * 5 < (b - a) * 4
    {
        return None;
    }
    Some((a, b))
}

// A brief loss at a confirmed cut can be an occlusion. Never shorten
// that edge on this evidence alone.
fn retain_cut(edge: usize, cut: usize, gap_us: i64) -> bool {
    edge == cut && (0..=200_000).contains(&gap_us)
}

pub(super) fn analyze(
    a: &TypesettingArgs,
    e: &Event,
    size: (u32, u32),
    sign: &detection::Sign,
    sample: u64,
) -> Result<Report> {
    let video = a
        .video_path
        .as_deref()
        .ok_or_else(|| error("Missing video"))?;
    let timeline = VideoTimeline::load(Path::new(&a.ass_path), Path::new(video))?;
    let to_frame = |ms: u64| -> Result<usize> {
        let video_ms = ms
            .checked_add_signed(a.offset_ms)
            .filter(|t| *t <= 2_147_483_647)
            .ok_or_else(|| error("Invalid video time"))?;
        Ok(timeline.first_frame_at_or_after(video_ms as i64 * 1000))
    };
    let start = to_frame(frames::ms(&e.start)?)?;
    let end = to_frame(frames::ms(&e.end)?)?;
    let anchor = to_frame(sample)?;
    if start >= end || end > timeline.frame_count() || !(start..end).contains(&anchor) {
        return Err(error("Select a visible sample within the video and event"));
    }
    let (left, right) = shot(timeline.scene_boundaries(), timeline.frame_count(), anchor);
    let mut r = Report {
        start_frame: start,
        end_frame_exclusive: end,
        shot_start_frame: left,
        shot_end_frame_exclusive: right,
        single_shot: start >= left && end <= right,
        cache_hit: timeline.cache_hit(),
        sampled_frames: 0,
        matched_frames: 0,
        proposed_start_frame: None,
        proposed_end_frame_exclusive: None,
        patch: None,
        warning: None,
    };
    if !r.single_shot {
        r.warning = Some("The event crosses a detected cut. Review the original interval.");
        return Ok(r);
    }
    if sign.score < 0.65 || sign.contrast < 1.5 {
        r.warning = Some("The reference is unclear. Keep the original timing.");
        return Ok(r);
    }
    let lo = start.saturating_sub(4).max(left);
    let hi = (end + 4).min(right);
    if hi - lo > 960 {
        return Err(error("Temporal analysis supports at most 960 frames"));
    }
    let times = (lo..hi)
        .map(|f| {
            (timeline.timestamp_us(f) / 1000 - a.offset_ms)
                .try_into()
                .map_err(|_| error("Invalid sample offset"))
        })
        .collect::<Result<Vec<u64>>>()?;
    let scores = visibility::scores(
        video,
        a.offset_ms,
        size,
        &sign.target,
        times[anchor - lo],
        &times,
    )?;
    r.sampled_frames = scores.len();
    r.matched_frames = scores.iter().filter(|s| **s >= 0.65).count();
    let Some((first, last)) = visible(&scores, anchor - lo) else {
        r.warning = Some("Visibility is ambiguous. Keep the original timing.");
        return Ok(r);
    };
    let (mut x, mut y) = (lo + first, lo + last);
    // A scan limit is not a transition. Extend only to a verified edge or cut.
    if (x == lo && lo != left) || (x != left && x - lo < 3) {
        x = start;
    }
    if (y == hi && hi != right) || (y != right && hi - y < 3) {
        y = end;
    }
    if retain_cut(
        start,
        left,
        timeline.timestamp_us(x) - timeline.timestamp_us(start),
    ) {
        x = start;
    }
    if retain_cut(
        end,
        right,
        timeline.timestamp_us(end) - timeline.timestamp_us(y),
    ) {
        y = end;
    }
    if (x, y) == (start, end) {
        return Ok(r);
    }
    let stamp = |f: usize| {
        let t = if f == 0 {
            0
        } else {
            (timeline.timestamp_us(f - 1) + timeline.timestamp_us(f)) / 2
        };
        format_ass_time_us(t - a.offset_ms * 1000)
    };
    let patch = TimingPatch {
        id: e.id,
        start: if x == start {
            e.start.clone()
        } else {
            stamp(x)
        },
        end: if y == end { e.end.clone() } else { stamp(y) },
    };
    let (s, t) = (frames::ms(&patch.start)?, frames::ms(&patch.end)?);
    if t.saturating_sub(s) < 250
        || !(s..t).contains(&sample)
        || to_frame(s)? != x
        || to_frame(t)? != y
    {
        r.warning = Some(
            "The inferred range cannot be represented safely in ASS. Keep the original timing.",
        );
        return Ok(r);
    }
    r.proposed_start_frame = Some(x);
    r.proposed_end_frame_exclusive = Some(y);
    r.patch = Some(patch);
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cuts_use_exclusive_end() {
        assert!(retain_cut(100, 100, 166_000));
        assert!(!retain_cut(100, 101, 166_000));
        assert!(!retain_cut(100, 100, 300_000));
        assert_eq!(shot(&[3, 10, 17], 20, 10), (10, 17));
        assert_eq!(shot(&[], 20, 19), (0, 20));
    }
    #[test]
    fn reject_reappearance_but_allow_brief_occlusion() {
        let mut s = [0.9; 22];
        s[..3].fill(0.);
        s[19..].fill(0.);
        s[8] = 0.;
        assert_eq!(visible(&s, 10), Some((3, 19)));
        s[7..11].fill(0.);
        assert_eq!(visible(&s, 13), None);
        assert_eq!(visible(&[0.; 20], 8), None);
    }

    #[test]
    fn preview_keeps_other_events_and_rejects_dialogue() {
        let source = "[Script Info]\nPlayResX: 320\nPlayResY: 180\n[Events]\nFormat: Layer, End, Start, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:05.00,0:00:01.00,Default,,0,0,0,,Spoken\nDialogue: 1,0:00:04.00,0:00:02.00,SIGN,,0,0,0,,SHOP\n";
        let doc = Document::parse_ass(source.into(), "rev".into()).unwrap();
        let args:TypesettingArgs=serde_json::from_value(serde_json::json!({"ass_path":"a.ass","video_path":"v.mkv","event_id":2,"temporal":true,"expected_revision":"rev","sign_styles":["Default"]})).unwrap();
        assert!(validate(&args, &doc.events[0], 4000).is_err());
        assert!(validate(&args, &doc.events[1], 2000).is_ok());
        let lines = ass_lines::dialogue_lines(source).unwrap();
        let preview = preview(
            &doc,
            &lines[1],
            &TimingPatch {
                id: 2,
                start: "0:00:02.25".into(),
                end: "0:00:03.50".into(),
            },
        )
        .unwrap();
        assert_eq!(
            preview.content,
            source.replace("0:00:04.00,0:00:02.00", "0:00:03.50,0:00:02.25")
        );
        assert_eq!(doc.content, source);
        assert_eq!(preview.revision, doc.revision);
    }
}

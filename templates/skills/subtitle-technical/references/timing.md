# Timing at shot boundaries

## Analyze the timeline

1. Match the video cut to the episode. Check offsets at the opening, recap, and credits. Resolve global offsets or differences between cuts before small adjustments.
2. Call `analyze_timing` with `path` and one timeline source. Prefer `video_path` when the task permits caching. The server uses ffprobe for timestamps and FFmpeg for scene detection. It caches results in `.keyframes` next to the subtitle.
3. For external timestamps, use `timecodes_path` or `frame_times_ms`. Use `fps` only for confirmed constant frame rates. Keep actual timestamps for variable frame rates. Check `video_offset_ms` when the timelines differ.
4. For external shot boundaries, use `keyframes_path`, `shot_boundary_frames`, or `shot_boundary_ms`. A codec keyframe alone cannot confirm a shot change.
5. Set `style_filter` to `["Default"]` by default. Keep `include_all_styles` off. Add `Default-Alt` or another style only after you confirm its use for dialogue.
6. Check the raw events, `skipped`, and `proposals`. Exclude songs, signs, titles, drawings, karaoke, motion, and timed effects even when they use `Default`.

The server starts with four-frame windows at both ends, a three-frame maximum gap, and a zero-frame target gap. The default minimum duration is 400 ms. The default scene threshold is 0.35. Treat these as algorithm settings. Follow the project's delivery rules.

## Review proposals

- Check each rule, warning, and neighboring event. Keep good timing on an existing master.
- Use the first frame of the new shot as the end boundary for dialogue that ends at the cut. The previous frame remains the last visible frame. Dialogue can continue across a cut.
- Remove accidental flashes or short gaps only when the adjustment preserves speech, reading time, and intentional pauses. Avoid early reveals, clipped syllables, and unintended overlaps.
- Review related gap changes together. Give confirmed shot boundaries priority over automatic gap closure.
- Without audio, report visual alignment separately from speech synchronization. Without a reliable timeline, limit the assessment to observable durations, gaps, and overlaps. Identify missing evidence.

## Apply selected changes

For an audit, return proposals only.

1. Check that the prepared ASS file still has the analyzed revision. If the revision changed, repeat the analysis.
2. Call `apply_timing` with `path`, `expected_revision`, and `patches`. For each selected proposal, copy `id` and map `proposed_start` and `proposed_end` to `start` and `end`.
3. Read the affected intervals again. Check positive durations, neighboring events, gaps, cuts, and available audio. Verify visible frames after ASS rounding.
4. [Audit the batch](../SKILL.md) against the exact times and IDs. Report the counts of analyzed events, skipped events, proposals, and applied changes. Explain important exceptions.

# Playback and delivery

## Timing and audio

Match the video cut and any offset before checking synchronization. Compare the opening, a middle scene, and the ending to distinguish a fixed offset from progressive drift. Include recaps, inserts, and post-credit scenes when present.

- Check for clipped speech, early reveals, unintended gaps, flashes, overlaps, and lingering events. Compare neighboring speakers. A pause, simultaneous line, or line across a cut can be intentional.
- Use `analyze_timing` for proposals. Supply one timeline source. Use `timecodes_path` or `frame_times_ms` for variable frame rates. Use `fps` only for confirmed constant frame rates.
- Use existing `keyframes_path`, `shot_boundary_frames`, or `shot_boundary_ms` for external shot data. Check `video_offset_ms`. A codec keyframe alone cannot establish a shot change.
- Video analysis can create a sibling `.keyframes` cache. Use it only when the task permits that write. For a read-only audit, use existing data or inspect playback without generating files.
- Confirm the dialogue styles before setting `style_filter`. Review the skipped items, warnings, and proposals. Check songs, signs, simultaneous speech, and timed effects independently. Short intervals can represent individual frames of a valid animation.
- Verify speech against audio. Shot alignment cannot establish speech synchronization. Do not accept or apply all timing proposals automatically.

## Visual composition

Use the exact subtitle revision and a matching video. Disable duplicate subtitle tracks. Aegisub.MCP does not render frames. Use an available renderer, player, or supplied renders. Identify the renderer and the intervals you checked.

1. Check dialogue placement, wrapping, frame edges, collisions, contrast, and readability at normal playback size.
2. Inspect signs, titles, credits, songs, and overlapping speakers together. Include masks, outlines, shadows, and highlights. Check for missing layers and visible source text that obscures the translation.
3. For animated signs, inspect entry, motion changes, occlusions, and exit. Check the frame before entry and the first frame after exit. ASS end times are exclusive.
4. Compare the image against the source where available. Check for shifted anchors, clipped letters, color changes, flicker, drift, and lost emphasis.
5. For a complete playback check, watch the full requested interval with audio. Mark still images and sampled playback as partial evidence. Distinguish an isolated test render from the final video.

## Fonts and package

- Check font families, variants, inline overrides, style resets, and visible glyphs. Verify accented letters, symbols, and other scripts that occur in the file.
- Distinguish declared fonts, installed fonts, packaged fonts, and the faces that the renderer actually selects. A local fallback can hide a missing attachment.
- If supported, use `collect_fonts` with `dry_run: true` for an audit. Check coverage warnings and planned copies.
  If the tool lacks this option, inspect renderer logs or existing inventories. Copy fonts only for authorized collection.
- If delivery includes a container, verify the intended episode, subtitle tracks, languages, titles, default and forced flags, attachments, and playback selection. Check the actual packaged subtitle when possible. A loose ASS file alone cannot establish package correctness.
- Check any required secondary track independently. Verify timing, content, and track separation. Do not create a missing track or treat an optional absence as a defect.

When a package check lacks the final container, report the gap. If the request covers only a standalone subtitle, leave container checks outside the verdict.

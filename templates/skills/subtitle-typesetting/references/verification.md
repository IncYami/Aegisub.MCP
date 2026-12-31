# Verify the composition

## Audit the ASS

Call `audit_subtitle` for each batch. Use `baseline_path`, `edited_path`, `expected_baseline_revision`, and `expected_edited_revision`. Use the displaced snapshot and its revision for the baseline. Compare the final working file with the initial backup when available.

Restrict `policy.allowed_event_ids` to the actual selection. An empty array permits all IDs. Set `policy.allowed_fields` for the intended changes. For a combined patch, allow only the fields that its operation requires.

| Operation | Audit policy and independent checks |
|---|---|
| Local override edit | Allow `Text` and `tags`. Compare the actual lettering before and after. Check every changed override. |
| Layer, style, or margin change | Allow only the affected ASS fields, such as `Layer`, `Style`, or `MarginV`. |
| Authorized change to an effect interval | Allow only the changed `Start` or `End` fields. Recheck relative transform times. |
| Authorized manual break count change | Allow `Text` and `escapes`. Check each break and verify all other characters. |
| Supported gradient reconstruction | Allow `Text` with `policy.allow_gradient_rebuild`. Inspect the rebuilt gradient. Avoid blanket tag permission for this operation. |
| New components | Isolate the creation batch. Set `policy.allow_event_count_changes` only for that batch. Verify each addition and the unchanged sequence of existing events. |

A tag change also changes the raw `Text` field. Permission to edit that field cannot enforce wording preservation. Compare the original and final text without override blocks. Ignore only explicitly approved differences. Check the order of escapes and the scope of each styled span.

Inspect every page, including policy violations and section changes. Keep reordering and unrelated edits disabled. If identity is `indeterminate`, compare each event against the planned operation. Check the complete sequence after additions. Report any unresolved mismatch. Do not loosen permissions to obtain a passing result.

If you find an unintended change, stop further writes. Identify the last verified revision and recovery snapshot. Do not overwrite concurrent work.

## Verify the render

Use `render_frames` in `composite` mode with the matching video. Check a player or supplied render if the tool is unavailable. If a request prohibits all writes, avoid preview files and caches. A source image alone cannot verify an edited subtitle.

1. Match the video cut, timestamp offset, subtitle revision, display geometry, and fonts. Disable duplicate subtitle tracks. Check for missing glyphs and font substitution.
2. Compare the clean image with the full composition at the same timestamp. Include simultaneous subtitles, masks, and effects. Inspect at normal playback size and at full resolution.
3. Check the frame before entry, the first visible frame, a middle frame, the last visible frame, and the first frame after exit. Use actual frame timestamps for variable frame rates. The end time is exclusive.
4. For motion, sample the transition boundaries and points of maximum displacement. Check the full interval at playback speed when available. Look for drift, jumps, flicker, clipping, and one-frame gaps.
5. Verify readability, contrast, anchor stability, perspective, edge quality, and overlap with other signs. Ignore dialogue overlaps. Check that the effect preserves the reading order.
6. After any correction, repeat the affected checks on the new revision. Never use a preview from an earlier revision as proof of the final result.

Report the event IDs, time ranges, and any remaining dependencies. Distinguish a file audit, an isolated test render, a check against the actual video, and playback review. State which checks remain open.

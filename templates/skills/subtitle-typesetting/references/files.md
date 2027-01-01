# ASS file workflow with Aegisub.MCP

Use the shared [MCP file guide](../../../references/mcp.md) for registration, revision checks, audits, and recovery. Use this reference for typesetting-specific operations.

## Inspect before editing

1. Check the current server tools and the file format. ASS supports the effects in this skill. Never insert ASS overrides into SRT or WebVTT cues.
2. Use `list_events` with `start_ms`, `end_ms`, and `include_raw: true`. Read all pages for the interval. Then use `style`, `layer`, or `kind` filters to isolate components. Include drawings in the inspection.
3. Use `get_event` with `include_raw: true` for each affected ID. Check `raw_text`, `editable`, and `read_only_reason`. The raw value contains only the ASS `Text` field.
4. Use `list_text_groups` to find repeated wording. Inspect the time, layer, style, and geometry of each member.
   If internal tags prevent group replacement, inspect each editable member separately. Preserve each layer's formatting.
5. Record the revision, IDs, intervals, dependencies, and intended field changes.

Request `include_metadata: true` to check layer, actor name, margins, and effect. Use `layer` to isolate a known layer.
If metadata is unavailable, read the local ASS without writing. Follow the declared `Format:` order.

For an inspection or proposal, stop before registration. Return the observed facts and any unverified assumptions.

## Fit a new sign

Use uppercase for visible sign text and titles before measuring them. Apply this rule to new and adapted signs.
Preserve accents, punctuation, ASS escapes, override tags, font names, and vector paths. Keep dialogue and lyrics in their approved case.
When you translate a master sign, retain its composition. Check the width again after conversion.

1. Start with a timed event and approved plain text. Call `analyze_typesetting` with `ass_path`, `expected_revision`, and `event_id`.
2. Supply `target` (x, y, width, height in PlayRes units) or `video_path` for local detection.
   Use the matching cut and `offset_ms`. To change the midpoint sample, set `sample_ms` inside the event.
   Check `detection.candidates` for position, color and tilt. A score cannot identify a sign by meaning.
   If several rows match, confirm the sign before supplying `region_id` for the same sample.
   If detection fails, try another sample or supply a manual rectangle.
3. Use `create` for a new single line. Set optional `min_font_size` and `max_font_size` for the design. Keep the existing style. Check the proposed color and rotation. For static masks, see [Cover source lettering](#cover-source-lettering).
4. Check bounds, clipping risk, overlaps, and warnings. The default `inspect` mode does not change the lettering.
5. Only for an explicit resize, use `adapt` on a simple positioned sign. Preserve existing designs during translation.
6. For an authorized change, pass only the proposed `id` and `raw_text` to `update_ass_events`. Verify the saved composite.

## Analyze one sign over time

Temporal analysis is opt-in. Set `temporal: true` with `video_path` for one sign and one selected region (`region_id`) or automatic region detection. Use `inspect` or `create`; `track_motion` is supported when needed. Do not combine temporal mode with masks, `batch`, `group_targets`, or complementary placement. The `.keyframes` directory beside the ASS is generated on a cache miss and shared with `analyze_timing`.

The result includes `start_frame`, `end_frame_exclusive`, `single_shot`, and `cache_hit`. It may include `patch: {id, start, end}` for review with `apply_timing`. Fit previews refer to the proposed interval. Analyze and inspect the sign across that interval; preserve uncertain or cross-cut intervals. The tool never writes the ASS. Before applying a reviewed patch, check the current revision and reanalyze. Dialogue is not changed.

## Place text near the original

Use this option for static signs when the original must stay visible. Prefer it when a mask would hide artwork or texture.

1. Confirm the original lettering in the video. Start with plain text in a timed sign event.
2. Set `mode: "create"`, `video_path`, and `complementary: true`. Omit `generate_mask` and `track_motion`.
3. For one sign, supply a confirmed `region_id` or the original rectangle in `target`. Use PlayRes units.
4. For simultaneous signs, use `batch`. Give each item an `event_id` and either `region_id` or `mask_target`.
   Here, `mask_target` identifies the original lettering. The server does not draw a mask.
   Omit item `target`. Put the primary event first. Use the same `group` for labels that need one size.
5. Check the proposed `target` and rendered `bounds` against the original.
   The server prefers clear space directly above the original. It preserves reliable, legible source ink and measurable shadow.
   It adds a thin contrasting outline only when needed. If local space cannot fit the sign, it tries a centered title area at the top.
   The top fallback can cross baked artwork, but it still avoids existing ASS signs.
   Keep the proposed outline tags together. Check the lettering at playback size. For a batch, read `batch_results` by event ID.
6. Preview entry, midpoint, and exit. Check contrast, nearby artwork, and the connection between each label and its original.
   If no position works, check the source rectangles or select a free area manually with normal `create` mode.

## Match a recurring sign

1. Find a composed sign with the same role in another scene of the same ASS. Confirm the ID at the current revision.
2. Use a static, single-line reference with centered alignment, position, wrap mode 2, and an explicit font size.
   Use the fitter's tag order `\an5\pos(x,y)\q2\fsN`, optional integer `\fsp`, appearance tags, then optional `\fn` and `\b0` or `\b1`.
   Skip compressed or animated references. For an explicit font, supply the approved base family in `font_candidates`. Use the same `fonts_dir`.
   For an inherited font, use the same ASS style. Keep the reference free of motion and drawing tags.
3. For one complementary sign, set `reference_id`. For a batch, set it on each item that has a reference.
   Use separate references for left and right labels. Use matching faces, sizes, and spacing in a group.
4. Supply the original region from the current shot. Never reuse a detection ID from another sample.
5. Check the proposal and warnings. The fit can reduce the shared size. Complementary placement prefers the previous anchor when safe.
   Masked batches use the current targets. Check contrast and outlines in the new scene. Preview both occurrences.

## Track a new moving sign

- For one shot between 250 ms and 15 seconds, set `track_motion: true` with `video_path`. Omit `target` and `min_scale_x`.
- Inspect the region first. Use the same sample, offset and region for `create`. Keep approved wording and timing.
- Check the confirmed targets in `motion.samples`. Use motion tags only when `motion.supported` is true.
- For an unmasked moving sign, check the destination above or below the source. Compare `target` with `source_target` when present.
  Use the complete `proposal.raw_text`. The motion report describes the source and can have a different position.
  Check the first and last visible frames, bright artwork, and passing shadows. Keep one color throughout the shot.
  Verify the outline where contrast changes. If the text cannot fit along the track, review the fixed top-center proposal.
- If tracking fails, check cuts, occlusions and competing regions. Never force a match or split the event without authorization.
- Render the approved edit again. Check the full interval when possible. Never apply tracking during translation alone.

## Protect the working file

- If the master must remain intact, make a complete working copy at an unused destination. Importing events alone does not preserve style definitions.
- For an existing working file, call `prepare_subtitle`. The server edits the file at `editable_path` in place. Keep `backup_path` and the original revision for comparison. Never edit `.autosave`.
- Use `create_ass` only when the request includes a new empty script. Use its `working_path` and revision. The base template supplies `Default`. Assign `Sign`, `Song`, or another style only if the file defines it.
- If the revision changed after inspection, read the affected events again. After a server restart, prepare the working file again.

## Choose the operation

| Task | Tool and fields |
|---|---|
| Edit existing tags or event properties | `update_ass_events` with `path`, `expected_revision`, and `patches`. Include each `id` once. Send only changed fields. |
| Add an authorized text component | `create_ass_events` with `destination_path`, `expected_revision`, and `events`. Each event requires `start`, `end`, and `text`. Use ASS times in `h:mm:ss.cc`. |
| Insert approved replacement wording while preserving an eligible effect | `replace_text` with `path`, `expected_revision`, `id`, and `visible_text`. For `replace_text_batch`, put each `id` and `visible_text` pair in `edits`. |
| Inspect and copy fonts for an explicit delivery request | `collect_fonts` with `ass_path` and optional `destination_path`. For inspection alone, require support for `dry_run: true` and set it explicitly. |

For a visible-text replacement, keep all numbered markers exactly once and in order. Match each styled span to the intended words.

For edits to tags, start from the **complete raw Text field**. Preserve unknown blocks, comments, resets, escapes, and unrelated formatting. Never put numbered placeholders from `visible_text` into `raw_text`. Do not send a full `Dialogue:` record as the text field.

For example, suppose event 42 contains `{\an5\pos(920,270)\bord2}EXIT`. The approved change moves the anchor to x = 960. This example shows one `patches` entry with JSON escaping.

```json
{"id":42,"raw_text":"{\\an5\\pos(960,270)\\bord2}EXIT"}
```

Use strings for `layer` and the margin fields. Use the exact existing style name. Preserve all timing unless the user authorizes an adjustment to the effect.

Keep `\N`, `\n`, and `\h` in their original sequence by default. If the project permits a specific count change, set `allow_escape_changes: true` only on that patch. Use one physical line per event.

### Select an approved family

For a new sign, use the [approved families](../../subtitle-technical/references/fonts.md#approved-sign-families).
Pass only suitable names in `font_candidates`. Use `mode: "create"` with `video_path`.
For example, set `"font_candidates": ["Lato", "Tinos", "Teko"]` for printed labels.
Use 1 to 8 distinct families. Put the preferred family first for ties.
Use `fonts_dir` to supply local files. Do not use a directory listing as the candidate list.

Check `font_family` and `font_variant` before applying the plan. Use `font_variant.weight` for the actual weight.
Keep the proposed `\fn` and `\b` together. The ASS name can include a weight suffix.
If verification fails, check the available files and the libass log. Do not substitute a different family.
For Mincho lettering, follow the [Shippori Mincho B1 weight guide](../../subtitle-technical/references/fonts.md#shippori-mincho-b1-weights).
Verify accented letters, stroke weight, and spacing in the composite.
If no approved family covers the text, obtain a suitable approved face or ask for a list change.
Do not retry without the restriction.
Omit `font_candidates` to keep a specified style family. Preserve existing lettering during adaptation.

### Check local fonts and collisions

Use the same `fonts_dir` for `analyze_typesetting` and ASS previews in `render_frames`.
Supply a trusted folder with up to 256 regular TTF, OTF, TTC, or OTC files totaling at most 128 MiB.
The renderer stages these files temporarily. It skips subfolders. It does not install fonts or change system font discovery.
Check the composite for font substitutions. An available folder does not guarantee a matching face.

Only signs reserve space for other signs. The default styles are `SIGN`, `SIGNS`, `TS`, and `Typesetting` (case-insensitive).
For other sign styles, supply their exact names in `sign_styles`. Never include dialogue or song styles.
Ignore overlap with dialogue. Do not report it or adjust either event.

- Set `collision_padding` in PlayRes units for the minimum gap between rendered bounds. The default is zero.
- Use `allow_overlap_ids` only for confirmed intentional layers, such as the sign's own mask. Refresh IDs after structural edits.
- Use `inspect` with a target to identify conflicts in `overlaps`. The check uses isolated bounding boxes, including outlines and shadows.
- For a static sign, `create` can shift the anchor inside the target. `adapt` preserves the anchor. Both can reduce the size.
- If no size fits, check the target and timing. Never move dialogue, hide other signs, or ignore unrelated IDs to force a fit.
- Check masks separately. Batch mask analysis does not check text placement.
- Render the full composition at entry, midpoint, exit, and near other event boundaries. Check automatic stacking and motion between samples.

The analyzer checks each shared sign interval at its midpoint. Animated events also use samples near both ends.
If the request exceeds 96 collision samples, the analyzer stops without a proposal.

### Check multiple labels

Read `detection.rows` from top to bottom. Each row lists candidate IDs from left to right. Confirm the reading order against the image.
For one sign, use `region_id`. For several static masks in the same interval, set `mode: "inspect"`, `generate_mask: true`, and `region_ids: [2, 5, 7]`.
Use distinct IDs from the same video, sample, and offset. Omit `target`, `mask_target`, `region_id`, and `track_motion` for a batch.
Read `masks` by region ID. Check warnings for omitted regions. The batch shares video samples and does not assign translated text.
Keep unrelated units, heights, and artwork visible.

### Plan static signs in one call

For simultaneous static signs with masks, call `analyze_typesetting` once with `mode: "create"`, `video_path`, `generate_mask: true`, and `batch`.
Use the current revision and the same sample, video offset, and fonts as the preview.
Supply 1 to 16 distinct sign events. Each event must contain one plain line of approved text.
All batch events must overlap in time, with start and end boundaries within 100 ms.
The server uses the actual shared interval and samples collisions over each event's own interval.
Set the top-level `event_id` to the first item. For each item, supply these fields.

- Use `event_id` for the ASS event. Use one confirmed `region_id` or a source rectangle in `mask_target`.
- Omit `target` to expand the lettering into clear space at the sampled times. The source mask stays separate.
- To limit placement, supply an explicit `target` in PlayRes units. Check the returned rectangle against nearby artwork.
- Check `appearance` for the estimated ink color, bold setting, and blur. A verified `font_variant` takes priority over the bold estimate. Without `font_candidates`, the server keeps the style's font family.
- To preserve the style's color, weight, and blur, set `match_typography: false` on that item.
- To share a font size, give up to eight labels the same `group` name. Omit the name for independent titles.

The server checks horizontal space at the anchor and near both ends. It can align labels that share a row.
For three or more labels with similar ink colors, it uses a common color, weight, and blur.
If the estimate is unreliable, the server keeps the style and returns a warning.
The default minimum batch font size is the larger of 8 and the script height divided by 72, rounded down.
Set `min_font_size` for a different minimum. Check legibility at playback size.
The server fits groups in order of first appearance. It checks other signs, masks, and earlier placements.
Keep rectangle and region fields inside each item. Omit `group_targets`, `region_ids`, and motion tracking.
If any mask or placement fails, check the reported events. The server returns no partial plan.
Read `batch_results` by ASS event ID. Check each `mask.target`, lettering `target`, and rendered `bounds`.
Analysis leaves the file intact. After approval, apply `proposal.raw_text` with `update_ass_events`.
Apply the base drawing and all overlays below the text. Refresh the revision after each edit.
Ignore overlaps with dialogue. For moving signs, analyze each sign separately.

### Fit a group of labels

Use one group for labels with the same visual role. Fit titles and captions separately.
In `create` mode, supply `group_targets` instead of `target`. Put the primary `event_id` first.
Use 2 to 8 distinct sign events with identical start and end times. Use one plain line per event.
Give each event its own rectangle in PlayRes units. Omit motion and masks.
For a shared family, supply `font_candidates` and `video_path` together. Otherwise, omit both.
For example, use `group_targets: [{"event_id": 4, "target": {"x": 100, "y": 400, "width": 180, "height": 36}}, {"event_id": 5, "target": {"x": 300, "y": 400, "width": 180, "height": 36}}]` with `event_id: 4`.
Use ASS event IDs here. Detection IDs identify image regions only.

The server selects one font size for the group. Set `min_scale_x` to allow limited horizontal compression for individual labels.
Check all entries in `group_proposals` by event ID. If the group does not fit, review spacing and bounds.
Apply the approved proposals together with `update_ass_events`. Check the full composition.

### Cover source lettering

Check `mask.kind` for `flat`, `gradient`, `texture`, or `gradient_texture`.
Static masks can follow the strokes to preserve exposed background. Color bands approximate a linear gradient.
Fine grain is an approximation. The server cannot restore hidden artwork or follow animated textures.
If the mask leaves visible seams or covers details, use complementary placement or adjust the composition manually.

Use `generate_mask: true` with `video_path` in `inspect` or `create`. Confirm the selected region before you use the drawing.
For a static sign, you can supply `target` with the video. Set `mask_target` to the source rectangle if the translation needs more space.
Use PlayRes units for both rectangles. Leave a small clear margin around the source ink.

The server checks the background and ink at the selected time and near both ends.
For a static mask, check the returned `target` against the source. Refinement can exclude a nearby rule or a separate block of text.
If the result excludes required text, select a more precise rectangle. Preserve nearby graphics and identifiers.
With `track_motion`, the server checks seven samples. It can match visible image patches during a short occlusion. Some samples can still be missing.
Check `motion.supported` before using the tags. If it is false, inspect the confirmed samples and warnings. The server withholds lettering and masks in this case.
Check the motion at entry, midpoint, exit, and across the hidden area. Confirm possible scene cuts against the video.
If a check fails, read the warnings. A text fit does not guarantee a mask.
A mask can hide nearby artwork. Check all three views with `render_frames`.

1. Use `mask.raw_text` as `text` in a separate `create_ass_events` event. Match the sign interval.
2. If `mask.overlays` is present, append each string as a separate drawing in array order. Use the same interval.
   Put the base below the overlays and the translated text above them. Use a neutral style without effects.
   Preview the masks alone before checking the complete composite.
3. Check the composite at entry, midpoint, and exit. Check adjacent shots and other signs.
4. To change a supported drawing, replace the complete `raw_text` with `update_ass_events`. Never send drawing coordinates to a translation tool.

Use one override block with `\p1` through `\p9`, a space-separated path that starts with `m`, and a final `{\p0}`.
Use `l` for lines, `b` for cubic curves, and `s`, `p`, and `c` for splines. Keep mixed text and drawing events intact.

Do not bypass a read-only warning by reconstructing a drawing or unsupported animation as plain text. If a configuration needs an undefined style or an unavailable tool, report the pending operation.

## Write and inspect

Group related patches into one atomic call when possible. Creation and updates are separate operations. Do not assume a transaction across calls. If a partial composition would damage the result, use a separate working copy or defer the coupled edits.

After each write, inspect the returned changes and save the new revision for the next call. Read the actual events again. Refresh IDs after structural changes. If another process changes the file, reconcile its edits before retrying. Never force a stale patch.

Run the [verification procedure](verification.md) before delivery.

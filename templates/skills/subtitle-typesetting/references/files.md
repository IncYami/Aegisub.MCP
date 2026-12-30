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

1. Start with a timed event and approved plain text. Call `analyze_typesetting` with `ass_path`, `expected_revision`, and `event_id`.
2. Supply `target` (x, y, width, height in PlayRes units) or `video_path` for local detection.
   Use the matching cut and `offset_ms`. To change the midpoint sample, set `sample_ms` inside the event.
   Check `detection.candidates` for position, color and tilt. A score cannot identify a sign by meaning.
   If several rows match, confirm the sign before supplying `region_id` for the same sample.
   If detection fails, try another sample or supply a manual rectangle.
3. Use `create` for a new single line. Set optional `min_font_size` and `max_font_size` for the design. Keep the existing style. Check the proposed color and rotation. The original lettering remains visible.
4. Check bounds, clipping risk, overlaps, and warnings. The default `inspect` mode measures without proposing edits.
5. Only for an explicit resize, use `adapt` on a simple positioned sign. Preserve existing designs during translation.
6. For an authorized change, pass only the proposed `id` and `raw_text` to `update_ass_events`. Verify the saved composite.

## Track a new moving sign

- For one shot between 250 ms and 15 seconds, set `track_motion: true` with `video_path`. Omit `target` and `min_scale_x`.
- Inspect the region first. Use the same sample, offset and region for `create`. Keep approved wording and timing.
- Check the seven targets in `motion.samples`. Use `\move` for linear travel and `\t` for rotation or uniform zoom.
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

The server rejects drawing commands in new or replacement raw text. Do not bypass a read-only warning by reconstructing a drawing or unsupported animation as plain text. If a configuration needs an undefined style or an unavailable tool, report the pending operation.

## Write and inspect

Group related patches into one atomic call when possible. Creation and updates are separate operations. Do not assume a transaction across calls. If a partial composition would damage the result, use a separate working copy or defer the coupled edits.

After each write, inspect the returned changes and save the new revision for the next call. Read the actual events again. Refresh IDs after structural changes. If another process changes the file, reconcile its edits before retrying. Never force a stale patch.

Run the [verification procedure](verification.md) before delivery.

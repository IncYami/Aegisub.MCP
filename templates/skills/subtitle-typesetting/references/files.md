# ASS file workflow with Aegisub.MCP

## Inspect before editing

1. Check the current server tools and the file format. ASS supports the effects in this skill. Never insert ASS overrides into SRT or WebVTT cues.
2. Use `list_events` with `start_ms`, `end_ms`, and `include_raw: true`. Read all pages for the interval. Then use `style`, `layer`, or `kind` filters to isolate components. Include drawings in the inspection.
3. Use `get_event` with `include_raw: true` for each affected ID. Check `raw_text`, `editable`, and `read_only_reason`. The raw value contains only the ASS `Text` field.
4. Use `list_text_groups` to locate recurring labels. Identical wording does not imply identical geometry. Inspect each occurrence. Do not apply a text group to change formatting.
5. Record the working revision, event IDs, intervals, dependencies, and intended field changes. If the server is unavailable, inspect readable material and return a proposed patch. Do not rewrite the ASS outside the server.

In version 0.9, the event view omits `Layer`, `Name`, margins, and `Effect`. A layer filter can confirm a known value. To identify unknown values, inspect the local ASS without writing. Read each `Format:` declaration, style definition, and script dimension as needed. Match IDs to `Dialogue:` records in file order, starting at 1. Do not count comments.

For an inspection or proposal, stop before registration. Return the observed facts and any unverified assumptions.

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
| Inspect and copy fonts for an explicit delivery request | `collect_fonts` with `ass_path` and optional `destination_path`. This operation writes files. Skip it during read-only checks. |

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

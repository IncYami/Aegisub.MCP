# Review subtitle files with Aegisub.MCP

## Inspect the translation

1. Identify the working subtitle and protected sources. If the user requests a separate output, copy the complete translation to an unused destination before editing. Keep the source structure.
2. Read `list_events` in pages. Record the selected IDs and the initial revision. Check adjacent events across page boundaries. Do not rely on a search that changes as you edit.
3. For semantic checks, pass available supporting tracks as `contexts` entries with `name` and `path`. For uncertain matches, use `get_event` with `diagnose_context: true`. For editorial work alone, omit source tracks.
4. Use `include_raw: true` to inspect formatting when necessary. Check text, timing, style, and surrounding events before classifying a line. A style name alone cannot establish its role.
5. Use `list_text_groups` to find recurring text when helpful. Check each occurrence in context. Identical text can serve different purposes. Apply corrections by individual ID.

For a read-only review, return findings without calling `prepare_subtitle`, writing logs, or changing files. If the server is unavailable, inspect readable files without writing. Report pending corrections separately.

## Apply corrections

1. Call `prepare_subtitle` on the working subtitle only. This registers the same file for edits. Keep `backup_path` and the initial revision for comparison. Never edit files in `.autosave`.
2. If the revision differs from the one you reviewed, check the affected events again. After a server restart, register the working file again.
3. Change visible text only. Preserve all event IDs, order, timing, layers, styles, margins, names, effects, comments, attachments, and unrelated sections.
4. Preserve numbered markers such as `{1}` and `{2}` exactly once each, in order. Keep each override on its intended span. Preserve the sequence and function of `\N`, `\n`, and `\h`. Never insert a physical newline into an ASS event.
5. Leave drawings, read-only events, and unsupported effects intact. Record proposed corrections that require manual formatting. Do not bypass text validation with raw ASS updates.
6. For a batch, call `replace_text_batch` with `path`, `expected_revision`, and `edits`. Use `editable_path` as the path. Each edit contains a unique `id` and the final `visible_text`. For one event, use `replace_text`. Skip unchanged events and empty batches.
7. If validation rejects a batch, correct the invalid edits before retrying. If another writer changes the revision, reread the file and reconcile pending changes. Never retry stale edits blindly.
8. Use the returned revision after each write. Update required [review records](records.md) with the actual outcome of each batch.

## Verify the result

For ASS, call `audit_subtitle` with `baseline_path`, `edited_path`, `expected_baseline_revision`, and `expected_edited_revision`. Compare each batch with its `autosave_path` and `previous_revision`. Compare the final working subtitle with the original review baseline.

- Set `policy.allowed_fields` to `["Text"]`. Restrict `policy.allowed_event_ids` to the intended IDs. An empty list allows all IDs.
- Keep structural changes disabled. Enable `policy.allow_gradient_rebuild` only for expected, supported gradient reconstruction. Inspect the resulting effect. Never permit arbitrary tag changes.
- Check all audit pages. Compare actual changes with the intended corrections. Verify the emphasis and placement of markers and escapes separately.
- If a change exceeds the approved scope, stop writing. Identify the affected revision and recovery snapshot. Preserve concurrent work.

For plain SRT and WebVTT cues, compare the result directly with the backup. Preserve cue boundaries, line breaks, timing, and metadata. Leave unsupported markup intact.

Reconcile the selected IDs with the review outcome. Count each event once per pass, even when both passes change it. Check scene continuity after the last batch. A successful file audit cannot establish translation accuracy.

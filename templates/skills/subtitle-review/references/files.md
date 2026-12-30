# Review subtitle files with Aegisub.MCP

Use the shared [MCP file guide](../../../references/mcp.md) for registration, revision checks, audits, and recovery. Use this reference for review-specific edits and verification.

## Inspect the translation

1. Identify the working subtitle and protected sources. If the user requests a separate output, copy the complete translation to an unused destination before editing. Keep the source structure.
2. Read `list_events` in pages. Record the selected IDs and the initial revision. Check adjacent events across page boundaries. Do not rely on a search that changes as you edit.
3. For semantic checks, pass available supporting tracks as `contexts` entries with `name` and `path`. For uncertain matches, use `get_event` with `diagnose_context: true`. For editorial work alone, omit source tracks.
4. Use `include_raw: true` to inspect formatting when necessary. Check text, timing, style, and surrounding events before classifying a line. A style name alone cannot establish its role.
5. Use `list_text_groups` to find recurring text when helpful. Check each occurrence in context. Identical text can serve different purposes. Apply corrections by individual ID.

For a read-only review, return findings without changing files.
For incremental review, pair `changed_since_path` with `changed_since_revision` only when event counts and positions remain stable.
Check neighboring lines. After a structural edit, use the full ASS audit and verify the ID map.

## Apply corrections

1. Prepare the working subtitle as described in the shared guide. Keep the reviewed baseline.
2. Change only visible text. Preserve emphasis, markers, line breaks, timing, and all other fields.
3. For a unique correction within one text span, use `replace_segment`. Never cross an override block.
4. For a whole event, use `replace_text`. For related events, use `replace_text_batch` with distinct IDs.
5. Leave drawings and read-only effects intact. Record proposed corrections that require manual formatting.
6. Verify each batch before updating the episode Journal.

## Verify the result

For ASS, call `audit_subtitle` with `baseline_path`, `edited_path`, `expected_baseline_revision`, and `expected_edited_revision`. Compare each batch with its `autosave_path` and `previous_revision`. Compare the final working subtitle with the original review baseline.

- Set `policy.allowed_fields` to `["Text"]`. Restrict `policy.allowed_event_ids` to the intended IDs. An empty list allows all IDs.
- Keep structural changes disabled. Enable `policy.allow_gradient_rebuild` only for expected, supported gradient reconstruction. Inspect the resulting effect. Never permit arbitrary tag changes.
- Check all audit pages. Compare actual changes with the intended corrections. Verify the emphasis and placement of markers and escapes separately.
- If a change exceeds the approved scope, stop writing. Identify the affected revision and recovery snapshot. Preserve concurrent work.

For plain SRT and WebVTT cues, compare the result directly with the backup. Preserve cue boundaries, line breaks, timing, and metadata. Leave unsupported markup intact.

Reconcile the selected IDs with the review outcome. Count each event once per pass, even when both passes change it. Check scene continuity after the last batch. A successful file audit cannot establish translation accuracy.

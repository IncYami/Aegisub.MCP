# Correct confirmed defects

Use this procedure only for requested fixes. In audit mode, leave the files unchanged and report suggested corrections.

## Set boundaries

Identify the issue, affected IDs, intended change, and evidence for the correction. For an excerpt, return the corrected selection with its original labels, markers, and timing.

For files, use Aegisub.MCP. If the server or required operation is unavailable, return a precise proposal. Do not rewrite the file outside the server. If the master must stay intact, use a complete working copy in an unused destination.

Limit edits to confirmed local defects. Leave uncertain readings, broad retranslation, style redesign, mass timing changes, and structural reconstruction for a separate task. Never delete apparent duplicates based on text equality alone.

## Apply the smallest safe change

1. Read the affected events and their neighbors. Check raw text, styles, layers, dependent effects, and the current revision.
2. Call `prepare_subtitle` on the working file before the first write. The original path remains active. Retain `backup_path` and the initial revision. Never edit `.autosave`.
3. If the prepared revision differs from the inspected revision, reassess the proposed edits. After a restart, prepare the working file again.
4. Separate batches by operation. Supply `editable_path` as `path` and the current revision as `expected_revision`. Skip unchanged events.
5. Inspect the result and use the returned revision for the next operation. If a revision conflict occurs, reread the file and reconcile external changes. Never force a stale edit.

| Correction | Operation | Limit |
|---|---|---|
| Confirmed typo or missing word | `replace_text` with `id` and `visible_text`, or `replace_text_batch` with unique IDs in `edits` | Preserve numbered markers, emphasis, and escape order. Leave unsupported markup and drawings intact. |
| Isolated ASS formatting defect | `update_ass_events` with `patches` and only the intended fields | For an override, provide the complete `raw_text`. Preserve approved lettering and unrelated tags. Never insert numbered placeholders into raw ASS. |
| Confirmed ASS timing error | `apply_timing` with selected `patches` containing `id`, `start`, and `end` | Use reviewed proposals from the same revision. Check both neighbors and the matching audio or visual evidence. |

Preserve `\N`, `\n`, and `\h`. Do not override escape protection to bypass a rejected edit. Do not use a raw update to bypass a read-only effect.

## Verify each correction

- Follow the [file comparison procedure](integrity.md). Use `autosave_path` and `previous_revision` as the batch baseline. At the end, check all changes against the initial backup.
- For visible text, restrict the audit to `Text` and the edited IDs. Permit `allow_gradient_rebuild` only for expected, supported reconstruction. Inspect the resulting effect.
- For an override change, allow `Text` and `tags`. Verify the exact override change and compare the lettering independently. For timing, permit only `Start` and `End`. For other fields, permit only those explicitly changed.
- For SRT or WebVTT, compare the corrected cues directly with the backup. Verify all unrelated fields and line breaks.
- If a batch changes anything unexpected, stop writing. Identify the affected revision and recovery snapshot. Do not restore over concurrent changes.

Read the corrected passage in context. Recheck wrapping after text changes, overlap after timing changes, and the complete composition after visual changes. Repeat the affected playback checks on the new revision. Keep unresolved checks open. A successful write alone does not close a finding.

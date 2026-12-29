# Subtitle editing with Aegisub.MCP

## Establish the baseline

1. Check the tools available in the current session. Work directly on subtitle files. Do not create intermediate episode JSON files.
2. Identify the master, source tracks, and working subtitle. For a new translation of a protected master, make a complete copy at an unused destination. Preserve the original format and all sections. Importing only events can lose styles and other data.
3. For an existing translation, identify the last verified revision and the remaining scope. Keep the original sources available for comparison.
4. Read `list_events` in pages. Record the IDs in scope before editing. Use `contexts` entries with `name` and `path` for supporting tracks. For uncertain matches, use `get_event` with `diagnose_context: true`. Use `include_raw: true` to inspect formatting.
5. Determine the role of each event from its content and context. Style names alone cannot distinguish dialogue, signs, and songs. A drawing can share a timestamp with a sign.
6. Before editing, call `prepare_subtitle` on the working file. Use its `editable_path`, `backup_path`, and revision. If the revision differs from the one you inspected, reassess the selection. Never edit a snapshot in `.autosave`.

If the MCP is unavailable, keep the files intact. Complete any requested text-only work that the available evidence supports. Identify pending file edits.

## Preserve the subtitle structure

- Change visible text only. Preserve the event count, order, IDs, timing, layers, styles, names, margins, effects, comments, and attachments.
- Use the visible text that the tool returns for each editable event. Keep each numbered marker such as `{1}` or `{2}` exactly once and in order. Match its formatting function to the translated span.
- Preserve `\N`, `\n`, and `\h` in their original sequence and corresponding semantic positions. Never insert physical line breaks into an ASS event.
- Leave drawings and read-only events intact. If an event needs translation but its formatting prevents a safe edit, record its ID and proposed text.
- For plain SRT or WebVTT cues, preserve the timing, cue boundaries, and line breaks. Leave unsupported markup intact.

## Write translation batches

1. Read the entire exchange before you translate individual events. Use small batches that keep related lines together. Save each completed batch.
2. For `replace_text_batch`, supply `path`, `expected_revision`, and `edits`. Each edit contains one unique `id` and its translated `visible_text`. For a single event, use `replace_text`.
3. Do not use raw ASS updates to bypass a rejected text edit. If validation fails, correct the affected edits and retry the batch. Keep unsafe cases separate.
4. After each write, use the returned revision. If another writer changes the file, read the new revision and reconcile the differences before retrying. After a server restart, prepare the working file again.
5. Track completed IDs against the initial selection. Do not page through a changing text search to determine what remains.

### Repeated text

`list_text_groups` can group identical visible text across unrelated scenes, styles, and speakers. Inspect every member. The `automatic_apply` flag describes technical eligibility only.

Use `replace_text_group` only if every member is in scope, supports automatic replacement, and needs the same translation. Supply the current `group_id`, `source_text`, `translated_text`, `path`, and `expected_revision`. Refresh groups after edits. Otherwise, translate by individual ID.

For example, a sign and a spoken command can both say "Stop". An identical source string does not establish an identical target phrase.

## Verify the output

- For ASS, call `audit_subtitle` with `baseline_path`, `edited_path`, `expected_baseline_revision`, and `expected_edited_revision`. Compare each batch with its `autosave_path` and `previous_revision`. Compare the completed work with the initial backup and its revision.
- Restrict `policy.allowed_fields` to `["Text"]`. Set `policy.allowed_event_ids` to the intended IDs. An empty list permits all IDs. Never rely on it to assert that nothing changed.
- Keep structural changes disabled. Allow `allow_gradient_rebuild` only for expected, supported gradient reconstruction. Inspect the affected events. Never allow arbitrary tag or escape changes.
- Check every audit page. If the result shows an unexpected change, stop writing and report the revision and recovery snapshot. Do not overwrite concurrent work.
- For SRT and WebVTT, compare the cues with the backup directly. The ASS audit does not cover these formats.
- Reconcile each selected ID with one outcome. Count translated events, intentional matches, and unresolved items separately. Check for missing events, repeated translations of overlapping context, and residual source text.
- Review unchanged text in context. Names and retained lyrics can remain identical. A structural audit alone cannot establish translation coverage.

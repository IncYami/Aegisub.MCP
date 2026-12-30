# Subtitle editing

Follow the [MCP file guide](../../../references/mcp.md) for file operations and recovery.

## Establish the baseline

1. Identify the master, working subtitle, and last verified selection. Keep all protected sources intact.
2. For a translation from a protected master, use a complete working copy. Importing events can lose styles and sections.
3. Record the selected IDs before editing. Use [track comparison](../../../references/context.md) for supporting sources.
4. Identify each event's role from the scene and content. A drawing can share a timestamp with a sign.
5. For authorized edits, prepare the working file and verify its revision against the inspected selection.

## Preserve the subtitle structure

- Change visible text only. Preserve the event count, order, IDs, timing, layers, styles, names, margins, effects, comments, and attachments.
- Use the visible text that the tool returns for each editable event. Keep each numbered marker such as `{1}` or `{2}` exactly once and in order. Match its formatting function to the translated span.
- Preserve `\N`, `\n`, and `\h` in their original sequence and corresponding semantic positions. Never insert physical line breaks into an ASS event.
- Leave drawings and read-only events intact. If an event needs translation but its formatting prevents a safe edit, record its ID and proposed text.
- For plain SRT or WebVTT cues, preserve the timing, cue boundaries, and line breaks. Leave unsupported markup intact.

## Write translation batches

1. Read the entire exchange. Keep related lines together in small batches.
2. Use `replace_text_batch` for multiple events or `replace_text` for one. Keep unsafe cases separate.
3. Track completed IDs against the initial selection. Avoid paging through a changing text search.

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

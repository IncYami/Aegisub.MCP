# Work with Aegisub.MCP

Use this guide before the first file operation. Follow the selected skill for task-specific checks.
For a supplied excerpt, work directly from the text.

## Select the operation

1. Check the tools and parameter schemas in the current session. Use only available operations.
2. Identify the protected sources, master subtitle, working subtitle, cut, and requested scope.
3. For a preview, proposal, or read-only audit, use only operations that leave files intact.
   Skip registration, font copies, and timing analysis that creates a video cache. For font inspection, require support for `collect_fonts` with `dry_run: true`.
4. If a tool is missing, inspect available evidence without editing. Report the missing capability and continue independent checks.

For project setup, preview `initialize_project` with `dry_run: true` and the absolute project directory.
Check the target language and preserved paths. Install only when requested. Existing files retain their contents.
For terminology and recurring decisions, follow [Project Knowledge](knowledge.md).

## Read the selection

- Call `list_events` with `path`. Use `offset` and `limit` (maximum 200) until you cover `matched_events`.
  Advance by the number of returned events. If the revision changes, restart the affected selection.
- Use `start_ms` and `end_ms` for events that overlap a time range. The end is exclusive.
  Use `style`, ASS `layer`, or `kind` (`text` or `drawing`) to narrow the result.
  Inspect all components before you isolate a visual layer.
- Search visible text with `query`. For a regular expression, also set `query_regex: true`.
- Call `get_event` with a one-based `id`. For ASS, count only `Dialogue:` records in file order.
  Use `include_metadata: true` for ASS `metadata` fields. Check `layer`, `name`, `margin_l`, `margin_r`, `margin_v`, and `effect`.
  Use `include_raw: true` for the original text field. Use `inspect_ass` for Script Info, global styles, and reference counts.
- For supporting tracks, follow [Compare subtitle tracks](context.md) before you interpret matches.
- For an incremental check, supply both `changed_since_path` and `changed_since_revision` to `list_events`.
  Use a saved baseline with reliable positional correspondence. Inspect adjacent events separately.
  After structural changes, use a full ASS audit and verify the ID map.

## Prepare an authorized edit

1. If the source must stay intact, make a complete working copy at an unused path.
2. For an existing working subtitle, call `prepare_subtitle` with `source_path` once per server session.
   Edit `editable_path` in place. Keep `backup_path` and the initial revision. Never edit files inside `.autosave`.
3. For a new empty ASS, use `create_ass` with an unused `destination_path`. Use the returned `working_path` and revision.
   For a new viewer track, follow the Notes skill for direct SRT delivery.
4. Compare the current revision with the inspected revision. If they differ, reread the affected material.
   Supply the current `expected_revision` for each edit. After a restart, register the existing working file again.

## Choose the smallest applicable edit

| Task | Operation |
|---|---|
| Replace one unique span inside one event | Use `replace_segment` with `id`, `old_text`, and `new_text`. Never cross an ASS override block. |
| Replace visible text | Use `replace_text` with `id` and `visible_text`. For an atomic batch, send unique IDs in `replace_text_batch.edits`. |
| Check repeated wording | Use `list_text_groups`. Inspect all members across styles, speakers, and scenes. |
| Apply one translation to a complete group | Use `replace_text_group` only when every member is in scope and needs identical wording. Require `automatic_apply: true`. Refresh groups after edits. |
| Preview a scene | Use the same `fonts_dir` for ASS previews and fitting. Use `render_frames` with `original`, `subtitles`, or `composite`. Supply `video_path` for video and `ass_path` with `expected_revision` for ASS. |
| Check moving text | Compare the source and destination in [motion previews](../skills/subtitle-typesetting/references/files.md#track-a-new-moving-sign). Require `motion.supported` and `fits`. Use `proposal.raw_text` for the final placement and contrast. |
| Measure a sign | Use `analyze_typesetting` with `target` in PlayRes units or `video_path` for local detection. Use `track_motion: true` only for a moving sign in one shot. Apply `collision_padding` only between signs. Use `sign_styles` for additional sign styles. Ignore overlaps with dialogue. For visual font selection, pass 1 to 8 [approved families](../skills/subtitle-technical/references/fonts.md#approved-sign-families) in `font_candidates` with `create` and `video_path`. Check `font_family` and `font_variant`. Keep the proposed `\fn` and `\b` together. Reserve `allow_overlap_ids` for intentional layers. Check `detection.rows` for region IDs. To keep static lettering visible, use `create`, `video_path`, and `complementary: true`. Preserve the observed ink and shadow when legible. Try a centered line at the top when no nearby area fits. Follow [placement near the original](../skills/subtitle-typesetting/references/files.md#place-text-near-the-original). For recurring signs, use [reference_id](../skills/subtitle-typesetting/references/files.md#match-a-recurring-sign) with a single complementary sign or on a batch item. For static signs with masks, use `create` with `video_path`, `generate_mask: true`, and `batch`. Omit item `target` for automatic expansion. Check `batch_results` by ASS event ID, including `appearance` and `bounds`. For a common font size without masks, use `create` with `group_targets` and read `group_proposals` by ASS event ID. Check refined mask bounds near rules and adjacent text. Use `region_ids` with `inspect` and `generate_mask: true` for static masks in one interval. `create` and `adapt` fit uppercase sign text. For flat backgrounds, static gradients, or fine textures, request `generate_mask: true` with the video. Preview `mask.raw_text` and all [mask overlays](../skills/subtitle-typesetting/references/files.md#cover-source-lettering) in order below the lettering. For opt-in temporal analysis, set `temporal: true` with `video_path` for one sign and `region_id` or automatic region selection. Use `inspect` or `create`, with `track_motion` when needed. Do not combine it with masks, batches, groups, or complementary placement. It can return `start_frame`, `end_frame_exclusive`, `single_shot`, `cache_hit`, and an optional `{id, start, end}` patch for `apply_timing`. The sibling `.keyframes` cache is created on a miss and shared with `analyze_timing`. Preview fit results against the proposed interval. Review before applying, recheck the revision, and reanalyze. Preserve uncertain or cross-cut timing; dialogue is untouched. |
| Change script properties or global styles | Use `update_ass` with `expected_revision`. Check the saved revision with `inspect_ass`. |
| Change ASS event fields or tags | Use `update_ass_events` with selected fields. Supply the complete text field for `raw_text`. |
| Change ASS timing | Review `analyze_timing` proposals. Send only approved patches to `apply_timing`. |
| Change ASS structure | Use `create_ass_events`, `insert_events_from_source`, `move_ass_event`, or `delete_ass_events` only within the authorized task. Refresh IDs immediately. |

For frames, select up to six `timestamps_ms` or `event_ids` (midpoints). Video time equals ASS time plus `offset_ms`.
Use `include_images: true` only for visual checks. Use `crop` in canvas pixels before scaling. Convert to PlayRes before fitting.
Both tools use temporary ASS snapshots. If all temporary writes are prohibited, skip subtitle rendering and fitting.

Keep each numbered marker once and in order. Preserve styled spans, escapes, and unrelated fields.
Respect read-only results. Never use a raw edit to bypass a rejected text edit.
Separate calls can succeed independently. If a call fails, check the current file before you retry.

## Verify or recover

1. Save the returned revision and the path of the displaced version. Reread the affected passages.
2. For ASS, call `audit_subtitle` with `baseline_path`, `edited_path`, `expected_baseline_revision`, and `expected_edited_revision`.
   Compare each batch with its immediate predecessor. Compare the final result with the initial baseline.
3. Restrict `policy.allowed_fields` and `policy.allowed_event_ids` to the approved changes.
   An empty field list permits no field changes. An empty ID list permits all IDs.
   Read every page. Check violations, tags, order, additions, removals, and changes outside dialogue.
4. For SRT or WebVTT, compare cue text, order, timing, and formatting directly.
5. Report unresolved issues. Update the [episode Journal](journal.md) only when requested for production work.

For an authorized full ASS rollback, verify the file and its own sibling snapshot before calling `restore_ass_version`.
Supply `path`, `version_path`, and the current `expected_revision`. The operation replaces the entire file.
If unrelated edits must remain, correct only the affected fields. Verify the result and refresh dependent locators.

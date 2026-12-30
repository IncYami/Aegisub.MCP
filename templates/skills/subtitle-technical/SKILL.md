---
name: subtitle-technical
description: Prepare ASS subtitles or run technical QC with Aegisub.MCP. Use for script properties, styles, event order, shot-based timing, and font collection. Leave translation, language review, and visual design of individual signs to their respective tasks.
---

# Prepare ASS subtitles

Work directly on the ASS file. No earlier localization stage, translation script, or intermediate JSON file is necessary.

If requested, use the [episode Journal](../../references/journal.md) for significant timing exceptions.
After retiming or reordering, verify affected locators. Leave files intact during audits and previews.

Consult [Project Knowledge](../../references/knowledge.md) only for applicable technical exceptions, such as a recurring sign style.
Report unresolved exceptions without changing permanent entries.

Follow the project's rules for the master subtitle, event order, timing, and delivery. Keep protected sources intact. Technical preparation does not authorize publication.

## Select the scope

- **Audit** — Inspect the subtitle and report findings. Do not register a file for editing or collect fonts. Video analysis can create a cache. If the user prohibits all writes, use inputs that require no cache.
- **Setup** — Identify the working subtitle. If the user requests structural changes, complete them before other tasks record event IDs. Keep existing timing and event order unless the request includes those changes.
- **Single task** — Change only the requested properties. For example, a timing request leaves styles and text intact.
- **Final checks** — Verify settings, style usage, and changes. Record unresolved display issues. Collect fonts only when delivery includes them. Do not repeat setup.

Before file work, read [MCP file operations](../../references/mcp.md). Read [cross-track context](../../references/context.md) only when the task compares tracks.

Read only the references that apply to the request.

| Task | Reference |
|---|---|
| Check the header, resolution, layout, color matrix, or line wrapping | [Script properties](references/script-info.md) |
| Configure or migrate styles | [Styles](references/styles.md) |
| Classify, sort, or clean up events | [Event organization](references/organization.md) |
| Adjust timing at shot boundaries or close gaps | [Timing](references/timing.md) |
| Select fonts, check coverage, or collect files | [Fonts](references/fonts.md) |

## Inspect the inputs

1. Identify the source subtitle, the destination, and the matching video cut when applicable.
2. Check which MCP tools the session provides. Read all relevant pages from `list_events`.
3. For ambiguous events, call `get_event` with `include_raw: true`.
4. Check the script header and style definitions separately. If the server lacks a reader, inspect the local ASS file without writing to it. Follow each section's `Format:` declaration.
5. If a tool is unavailable, complete independent tasks and report the missing operation. Do not rewrite the ASS outside the server or insert override tags to simulate global changes.

## Apply authorized changes

1. For a new, empty script, call `create_ass` with an unused path. Use the returned `working_path`.
2. For an existing file, call `prepare_subtitle` on the **working subtitle**. If the source must remain intact, first make a complete working copy at an unused path.
3. Use `editable_path` for edits to the existing file. This path points to the file you prepared. Keep `backup_path` as the baseline. Never edit files in `.autosave`.
4. Record the initial path and revision. After a server restart, prepare the existing working subtitle again.
5. Separate batches by purpose. Supply the current `expected_revision` for each write. Use the revision that the server returns for the next operation.
6. If another process changes the revision, read the current file again. Reevaluate pending changes before you retry.

Preserve all unrelated text, tags, escapes, timing, layers, fields, comments, attachments, and sections. Leave language edits and individual sign effects outside this task.

## Check the delivery

For a technical QC request, inspect the delivered file without registering it for edits.
Check headers, styles, event order, empty or invalid intervals, unexpected overlaps, fonts, and required assets.
Verify speech and cuts against matching media when available. Distinguish intentional gaps and hidden reactions from missing content.
For packaged delivery, verify the actual tracks, language flags, attachments, and playback selection in the final container.
Compare revisions only when the baseline and scope support that comparison. Report affected times and any missing playback evidence.

## Verify each batch

- Call `audit_subtitle` with the exact paths and revisions before and after the batch. Use the previous snapshot or the initial backup for the first edit. Check every page.
- The default policy permits `Text` changes. Set `policy.allowed_fields` and `policy.allowed_event_ids` to match the batch. For timing, allow only `Start` and `End`. For style assignment, allow only `Style`.
- Allow reordering only in a separate batch for that purpose. For header or style changes, check the exact differences outside `Dialogue`. A section hash alone cannot identify which keys changed.
- If the audit reports `indeterminate`, compare each event by position with the approved patches. Verify all other fields. For structural changes, verify the full permutation against the ID map. Report any unresolved uncertainty. Do not relax the policy to make the audit pass.
- If you detect unexpected changes, stop writing. Identify the affected revision and the recovery snapshot. Do not restore a snapshot over concurrent edits.

Report the file, changes, preserved data, counts by operation, warnings, and pending work. Distinguish proposals from applied changes. Report structural, visual, and audio checks separately. Claim only the checks you performed.

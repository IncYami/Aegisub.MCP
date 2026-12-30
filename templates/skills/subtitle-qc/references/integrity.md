# File integrity and coverage

Use the shared [MCP file guide](../../../references/mcp.md) for the common audit and recovery workflow. This reference covers QC comparison choices.

## Identify the correct candidate

Match the file or track to the episode, edition, language, and intended audience. Distinguish full subtitles, signs-only tracks, alternate versions, and optional notes. A signs-only track can legitimately omit dialogue.

Use `list_events` to obtain the revision and event inventory. Page through the complete selection. Keep one revision across pages. Account for all tracks and event types within scope. Do not use only search results as the inventory.

Use `get_event` with `include_raw: true` for suspicious events. `raw_text` contains only the ASS `Text` field. Request `include_metadata: true` to check layer, name, margins, and effect. Read the declared `Format:` order when you inspect the local file. Count `Dialogue:` records for event IDs and keep comments separate.

Check both file order and playback order. A project can group dialogue, songs, and signs in separate blocks. Use time windows to find simultaneous events across blocks. Do not flag a time jump between groups as a synchronization error.

## Inspect a standalone file

- Check decoding, format, section structure, time syntax, positive durations, and required fields. Inspect the first and last expected passages for truncation.
- For ASS, verify style references, named resets, overrides, escape sequences, and drawing boundaries. Look for misplaced tags, broken braces, conflicting placement tags, or leaked editing markers.
- Inspect script resolution, layout, wrapping, color matrix, and border scaling against the project and video when available. An unfamiliar value alone is not a defect.
- Check comments, drawings, karaoke, and animation in context. A drawing can have empty visible text. A tool's read-only status does not mean that the event is corrupt.
- For SRT and WebVTT, inspect cue boundaries, identifiers, timestamps, line breaks, markup, and format-specific metadata. Preserve valid multiline cues and intentional overlaps. Do not apply ASS audit rules to these formats.
- Report unsupported inputs separately from malformed inputs. If parsing fails, identify the affected region and the checks it prevents.

## Compare revisions

Choose a baseline suited to the question. A master can establish expected coverage. An approved translation can reveal later wording changes. The pre-fix snapshot establishes the exact effect of a QC correction.

If no suitable baseline exists, continue the standalone inspection. Report which comparisons remain unavailable. Never compare the candidate with itself to establish completeness.

For two ASS revisions, use `audit_subtitle` with `baseline_path`, `edited_path`, `expected_baseline_revision`, and `expected_edited_revision`.

1. Derive the permitted changes from the actual task. The default policy allows `Text` changes. For a comparison that expects no changes, explicitly set `policy.allowed_fields` to `[]`.
2. If only specific events can change, supply their IDs in `policy.allowed_event_ids`. An empty ID list permits every ID. Inspect fields and IDs together. A broad list can hide an incorrect change to an individual event.
3. Inspect all pages of `differences`. Check `policy_violations`, event counts, additions, removals, moves, and changes outside dialogue. Compare the affected sections directly when the report gives only hashes.
4. For unchanged ASS text, use `include_unchanged_ids` when useful. Verify each relevant match against its purpose. Identical text can be intentional.
5. If `event_order_status` is `indeterminate`, check the expected edits, intervals, and complete event records. Use the approved ID map after a reorder. If identity remains uncertain, mark the comparison incomplete.
6. For a selection, distinguish differences elsewhere in the file from violations within the requested scope. After a QC edit, investigate any unplanned change anywhere in the file.

Use `changed_since_path` with `changed_since_revision` for a positional search only when event correspondence is reliable. After structural edits, use the full audit. For different formats, compare passages by time and meaning. Never assume matching numeric IDs across independent tracks.

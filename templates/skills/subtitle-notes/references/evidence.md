# Approvals and evidence

Use the shared [cross-track context guide](../../../references/context.md) for track alignment and diagnostics. This reference covers approved-note evidence.

Use the [Journal guide](../../../references/journal.md) to interpret localized states and review coverage.

## Establish the review boundary

Use only confirmed entries from a completed review scope in the Journal or an equivalent approved list. Match the episode, cut, target language, and review revision when available.

Do not use proposed, pending, or rejected entries as a candidate list. Do not search the episode or history to discover explanations.

| Review state | Action |
|---|---|
| Explicitly complete with no confirmed entries | Report that no track is necessary. Leave any existing file untouched. |
| Missing approval or ambiguous list | Identify the missing decision. Do not infer approval from a plausible explanation. |
| Approval for a selection only | Work only on the confirmed selection. Preserve unrelated cues. Do not replace a complete track with a partial one. |
| Confirmed entry with insufficient evidence | Identify the missing evidence and defer that entry. Continue independent checks. |
| Structural check of an existing SRT without review records | Check the file format. Report that approval and narrative timing remain unverified. |

Distinguish supporting evidence, the reveal point, and the note display interval.
Verify wordplay, source readings, and sign text independently of IDs and timestamps.
Follow project requirements for IDs and headings.

## Read only the relevant passage

1. For an ASS, SRT, or WebVTT track, call `get_event` with `path` and the recorded `id`. Check the returned revision, time interval, and wording. Treat IDs as local to a file revision.
2. If the entry cites a time range, use `list_events` with `start_ms` and `end_ms`. Read all pages within that window. Include only the nearby context needed to check the explanation or its timing.
3. If formatting obscures the wording, request `include_raw: true`. Distinguish real text from ASS overrides, drawing commands, and numbered placeholders.
4. If the entry depends on a cited source track, pass it in `contexts` with `name` and `path`. For uncertain matches, use `get_event` with `diagnose_context: true`. Check speakers and neighboring clauses. A time match alone cannot establish the text of a sign.
5. If the project requires a reviewed extract, consult only the identified records in that extract. Do not generate a new extract. If the server is unavailable, use supplied passages or targeted local reads without changing inputs.

Follow the project's source policy for dialogue, signs, and lyrics. Consult additional evidence only when the approved explanation needs it. Never claim an audio or image check from a transcript alone.

## Resolve changes since review

If an event moved or the revision changed, compare the recorded times, wording, and surrounding exchange. Use an approved ID map when available. A matching number or repeated phrase alone cannot identify the passage.

If the same passage is clear and only its timing changed, use the current times. If the wording changes the premise, defer the affected note for review. Do not silently transfer an explanation to another scene.

If the main translation omits essential information, flag the passage for review. Never use an optional note to repair the main subtitle.

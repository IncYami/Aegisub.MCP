# SRT delivery

## Select the destination

Use the project's naming convention or the requested path. Otherwise, place `<episode>.<language-tag>.NOTES.srt` beside the main subtitle. Use the episode identifier once. Avoid duplicate language tags, stage suffixes, and accidental overwrites.

Verify that the destination is distinct from every protected input, including the main track when it is already an SRT. Check for path aliases before editing. Keep the source subtitle and approval records read-only.

## Choose the operation

- **Preview or check** — Return the requested result in the response. Do not call `prepare_subtitle` or write files.
- **New track** — Write the approved cues directly as a plain UTF-8 SRT. Use an unused path. Do not create an ASS or an intermediate data file.
- **Existing track** — Read the full notes SRT before changing it. Match existing notes by meaning, passage, and interval. Cue numbers can change. Preserve valid notes outside the requested scope. Leave an identical file untouched.

Aegisub.MCP 0.9 can read SRT and replace text in existing plain cues. It cannot create an SRT file, insert SRT cues, or change their timing. Use direct SRT output for those operations. Never route notes through ASS creation, timing patches, or `audit_subtitle`.

For a text-only correction to an existing plain SRT, use the following workflow when the server supports edits.

1. Read the current notes revision and affected cue IDs. Confirm that each cue is editable.
2. Call `prepare_subtitle` only on the notes SRT. Check the revision against the file you inspected.
3. Use `replace_text` with `path`, `expected_revision`, `id`, and `visible_text`. For `replace_text_batch`, send unique `id` and `visible_text` pairs in `edits`.
4. Use the returned revision after each write. Verify that cue times, order, and unrelated text remain intact. Never edit `.autosave`.

For an authorized structural update or direct file edit, preserve a recoverable original. Validate the complete replacement before saving it. Recheck the destination for concurrent changes. If it changed, reread and reconcile the new content before writing. Do not replace an existing file with an incomplete reconstruction.

## Format each block

Use a sequential index starting at 1. Put the interval on the next line. Use real line breaks in the text and one blank line between blocks. Follow the target profile and project rules for quotation marks.

Example from the [timing procedure](timing.md) and [wording example](wording.md).

```srt
1
00:18:17,070 --> 00:18:25,790
Em inglês, "knight" (cavaleiro) e "night" (noite) têm o mesmo som.

```

## Verify before delivery

- Reread the complete SRT, including unchanged cues. If available, use `list_events` to parse the output and inspect all pages. Check the serialized file separately for numbering, encoding, and separators.
- Confirm sequential indices, nonempty text, valid timestamps, positive durations, and chronological start times. Overlap alone is not a format error.
- Remove unintended markup, ASS tags, literal `\N` escapes, numbered placeholders, duplicate explanations, and production commentary from newly authored text.
- Trace each new or changed cue to its confirmed entry and matching passage. Verify the reveal time, end boundary, and reading effort. Check preserved cues for conflicts without silently deleting them.
- Recheck the reviewed subtitle revision and the approved evidence. If inputs changed during the task, verify affected cues again. Identify unresolved conflicts and do not present a partial track as complete.
- Confirm that the main track and review records remain unchanged. Report file validation separately from any actual playback check.

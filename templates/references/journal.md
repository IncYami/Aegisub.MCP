# Episode Journal

Use one Markdown Journal per episode and target language. All six skills share it.
Keep the viewer SRT separate. Use [Project Knowledge](knowledge.md) for approved recurring choices. Record promotions with the relevant decision ID.

## Find or create the Journal

1. Identify the series, episode, target language tag, and cut. Use the episode key from the project, including season or special identifiers.
2. Look beside the working subtitle for `<series>.<episode>.<language>.Journal.md`. For example, use `Example.01.pt-BR.Journal.md`.
3. Reuse the project path if it already identifies the same episode and language. If several cuts share a Journal, label their entries separately.
4. For previews, audits, proposals, and read-only or text-only requests, leave files intact. Report findings in the response.
5. On the first authorized production update, copy the [Journal template](journal-template.md) to the episode path if necessary.
   Any skill can start it. If the episode or language is unclear, resolve the identity before writing.
6. Use the target language for headings, states, and entries unless the project specifies another language.
   Treat translated states as equivalent. For example, `Confirmada` means `Confirmed` in pt-BR.
   Keep IDs stable. Preserve source quotations, filenames, and language tags. Remove unused example fields and template comments.

If the project has separate translation notes, review notes, or change logs, consult only relevant entries.
Carry forward useful decisions and explicit approvals with their original locators. Keep the old files intact.
Do not infer approval from a translation proposal, an edit, or a missing list.
Use the Journal for subsequent updates. Avoid duplicate logs.

## Update the record

Read the relevant sections before work. After each completed batch, check for concurrent edits and merge only your changes.
Preserve other scopes, earlier decisions, and manual edits. Verify the saved Markdown.
If a write fails, report the affected entries and the last saved scope. Never report unsaved work as complete.

### Production status

Record the stage, covered selection, state, and last verified revision when available.
Use Not started, In progress, Blocked, Complete, or Skipped. Record a reason for a blocked or skipped stage.
Keep semantic and editorial coverage separate. Mark only the verified scope complete.
Record viewer note delivery separately from candidate approval.
If a change affects a completed check, reopen only the affected scope.

### Editorial decisions

Assign `D001`, `D002`, and subsequent IDs to decisions that help a future editor understand or verify the result.
Record the final choice and its reason. Include a short source quotation only when it explains the choice.
Examples include wordplay, character voice, a meaningful adaptation, and an exception to a style rule.

### Viewer notes

Assign an `N` ID to each distinct explanation. Record its origin, evidence, mechanism, remaining loss, and point to explain.
Keep essential meaning in the subtitle. Use [Compare subtitle tracks](context.md) when evidence spans tracks.

- Identify the source track, cut, revision, evidence events, and evidence time range when available.
- Record the reveal point when the viewer first has enough information to understand the explanation.
- Record the display interval when you time the note. Start at or after the reveal point.
  An explanation can use earlier evidence and stay visible across later events.
- If a locator changes, verify the wording and timing again. Reopen semantic review if the premise changes.
  Keep unknown values pending. Do not invent a display interval to confirm a candidate.

Use these states.

| State | Meaning |
| --- | --- |
| Proposed | A candidate awaits semantic review. |
| Pending | Identify the evidence or decision still required. |
| Confirmed | Semantic or full review approved the explanation for the final wording. |
| Rejected | Give a short reason. Retain the entry to prevent repeated investigation. |

For each reviewed scope, record whether the list is open or complete.
Close it only after semantic or full review resolves every candidate in that scope.
If none qualify, explicitly record zero confirmed entries for that scope.
An empty template does not establish approval. Editorial review preserves decisions and flags changed premises for semantic review.
Notes can use an equivalent final approval supplied by the project. Never use a change history as approval.

### Open issues

Assign a `P` ID to each blocker. State what needs verification, which skill can resolve it, and what evidence is missing.
On resolution, remove the active item and retain its ID and outcome in the history or linked decision.

### Change history

Summarize consequential corrections, reversals, and handoffs. Include the stage, affected scope, and entry IDs when relevant.
For a significant correction, preserve the previous and final wording or link to the decision that records both.
Skip routine punctuation, individual timing adjustments, draft attempts, tool calls, and repeated status summaries.

## Keep entries traceable

- Assign the next unused number within each prefix. Never renumber or reuse IDs, including resolved issues.
- Update each decision or candidate in place. Link related entries by ID. Avoid copying full dialogue or repeating explanations.
- For passage-specific entries, record the track, event IDs, time range, and revision when available.
  Add a short text fragment if needed to distinguish repeated lines.
- After retiming or reordering, verify the passage against its wording and context before updating locators.
  If the match is uncertain, flag the entry for review. Never transfer approval by event number alone.

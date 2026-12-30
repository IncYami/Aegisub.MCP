---
name: subtitle-review
description: Review existing anime subtitles or excerpts for source accuracy, target-language writing, or both. Use for semantic review, editorial revision, proofreading, and dialogue editing. Apply the target editorial profile. Report findings or correct selected text with Aegisub.MCP. Handle textual QC. Leave timing and visual checks to Technical and Typesetting.
---

# Review subtitles

Start with an existing translation. Accept work from any translator or project. No prior Journal or intermediate files are necessary.

If requested, use the [episode Journal](../../references/journal.md) for decisions and open issues. Keep reports and previews read-only.

Follow [Project Knowledge](../../references/knowledge.md) for recurring choices. During authorized semantic or full review, promote only supported recurring decisions.
For editorial review, flag conflicts without changing permanent entries.

## Select the review mode

Follow the requested scope. Accept either a mode name or a description of the task.

| Mode | When to use it | Procedure |
|---|---|---|
| `full` | Both checks, or a review without a narrower scope | Check [meaning](references/semantic.md), then [writing](references/editorial.md). Verify the final wording wherever source evidence is available. |
| `semantic` | Accuracy, omissions, interpretation, or comparison with a source | Use [semantic review](references/semantic.md) only. Keep accurate wording even if another phrasing sounds smoother. |
| `editorial` | Editing, proofreading, fluency, or target-language style | Use [editorial review](references/editorial.md) only. Work from the translation. No original track is necessary. |

Decide separately whether to report or apply changes. If the user requests findings, suggestions, or a read-only check, leave all files intact. If the request does not establish permission to edit files, return proposals. For an excerpt, return the requested text or findings directly.

## Establish the scope

1. Identify the episode, working translation, selected events, and output. Review dialogue, narration, signs, or lyrics as requested. Use surrounding events for context only.
2. Use the target language in the request or the project's declared target. If the target remains unclear, ask. Do not infer the target from the conversation language.
3. Read the complete target profile at `../../languages/<language-tag>.md` relative to this skill directory. Match the installed filename, including case. For `pt-BR`, use `../../languages/pt-BR.md`.
4. If the profile is missing, check project mappings and user-supplied profiles. Never silently substitute another locale. Use general conventions only when the user or project permits them. Otherwise, report the missing path and ask which profile to use. Continue any independent source checks.
5. Consult relevant project instructions, approved terminology, character profiles, and earlier decisions when available. Keep project-specific rules in the project. Apply technical English conventions only to instructions.
6. For `semantic` and `full`, identify the evidence for each selected passage. If evidence is missing, mark the affected passage as unverified. In `full`, continue safe editorial work. In `semantic`, report the gap without switching to editing.

## Review each scene

- For files, first read [MCP file operations](../../references/mcp.md), then follow [File workflow](references/files.md). For semantic or full review with supporting tracks, also read [cross-track context](../../references/context.md). For excerpts, preserve IDs, timestamps, speaker labels, line breaks, `\N`, and numbered markers. Keep emphasis on the corresponding words.
- Read complete exchanges across event and batch boundaries. Keep a clear reason for every proposed change. Retain good solutions.
- In `full`, carry the corrected meaning into the editorial pass. Compare the final text with the original translation and any available source evidence. Drop any polish that weakens accuracy or voice. Submit one final correction per affected event.
- If the selected mode cannot resolve a problem, flag it separately. Do not expand the scope of the edit.
- For requested viewer notes, confirm, reject, or defer each candidate during semantic or full review.
  Give the reviewed scope, evidence, and decision in the response or requested Journal. State when none qualify.
  Editorial review preserves approvals. Flag changed premises for semantic review.

## Check the final text

For textual QC, inspect the requested scope without editing. Check voice, consistency, readability, and unintended text.
For semantic checks, verify missing or repeated clauses, speaker identity, negation, and reveal order.
If coverage is uncertain across different cuts or segmentations, check the affected passages in both directions.
Respect approved cuts and redundant sound omissions. Report meaningful losses separately from uncertain matches.

## Deliver the result

Give the requested output first. Identify the mode, scope, evidence, and any limits when a report is appropriate. Separate proposed edits from applied changes. Distinguish accuracy checks from editorial checks, especially for incomplete source coverage.

Report a clean review if the translation already works. Never claim full coverage for unchecked passages. Do not publish a release or generate a viewer notes track.

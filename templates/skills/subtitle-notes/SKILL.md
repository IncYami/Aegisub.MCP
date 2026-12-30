---
name: subtitle-notes
description: Create, update, or check an optional SRT track of viewer notes for anime. Use confirmed review entries and their matching subtitle passages to explain wordplay, written forms, and cultural references. Use Aegisub.MCP for targeted reads and supported cue edits. Keep the main subtitle intact. Leave candidate discovery and approval to translation and review.
---

# Prepare viewer notes

Create a separate, optional track for viewers who want context that the translation cannot convey naturally. The main subtitle must make sense on its own.

## Select the task

- **Create** a plain SRT file from confirmed entries for the requested episode and language.
- **Update** an existing notes track. Preserve valid cues and changes outside the requested scope.
- **Check** the notes against the approvals, timing, and output format. Report findings without writing files.
- **Preview** the proposed wording or SRT blocks in the response. Do not create files.

Accept a completed review from any team. No specific skill, subtitle provider, or source language is required. Never edit the main subtitle, source tracks, glossary, or review decisions.

Before file work, read [MCP file operations](../../references/mcp.md). Read [cross-track context](../../references/context.md) when an approved entry cites another track.

Read confirmed entries in the [episode Journal](../../references/journal.md) or use an equivalent approved list.
After verified SRT delivery, record the covered scope, source revision, and delivered candidate IDs in Production status.
Keep approval states intact. For checks and previews, leave all files intact.

Use [Project Knowledge](../../references/knowledge.md) only to verify evidence cited by an approved explanation.
Never use the glossary to discover or approve viewer notes.

## Resolve the inputs

1. Identify the episode, cut, target language, reviewed subtitle, and confirmed entries. Follow the project's review and handoff rules.
2. Read [Approvals and evidence](references/evidence.md). Distinguish an explicitly empty list from a missing or incomplete review. Do not search the episode for additional candidates.
3. Use the target language in the request or project. Read the entire matching profile before writing or assessing language. Resolve `../../languages/<language-tag>.md` from the directory containing this `SKILL.md`. For example, `pt-BR` selects `../../languages/pt-BR.md`.
4. If the profile is missing, check explicit project mappings and supplied profiles. Never silently substitute another locale. Use general conventions only when the user or project permits them. Otherwise, ask which profile to use. Continue independent format checks.
5. For multiple languages, verify the residual loss in each translation separately. Use a separate profile and output for each language.

## Build the track

1. Check only the passages needed for each approved explanation. Follow [Viewer wording](references/wording.md) to express the point in the target language.
2. Follow [Timing](references/timing.md) to place each cue after the relevant information becomes available. A cue can span several events.
3. Follow [SRT delivery](references/delivery.md) to create or update the track directly. Do not create intermediate JSON files.
4. Reread the entire notes track. Verify the wording, cue boundaries, and source revision before delivery.

## Deliver the result

Return the requested preview, findings, or output path. Distinguish confirmed entries from emitted cues. Report merges, omissions, unresolved evidence, and any checks you could not perform. Keep production details outside the SRT.

If no entry qualifies, explain why. Never create an empty file or delete an existing track. Do not claim a complete episode when only a selection has approval.

---
name: subtitle-qc
description: Run final quality control on anime subtitles, selected scenes, or a release package. Check coverage, regressions, file integrity, timing, fonts, and rendered playback. Use Aegisub.MCP for subtitle inspection and authorized fixes. Report defects and missing evidence separately. Leave extensive translation, editing, and redesign to dedicated tasks.
---

# Check subtitle quality

Follow the [episode Journal](../../references/journal.md) for authorized production changes. Audits, read-only checks, and previews do not write to the journal.

Check the delivered wording against applicable [Project Knowledge](../../references/knowledge.md).
Report conflicts without changing permanent entries.

Evaluate the actual delivery candidate. Accept subtitles from any team. No previous skill or specific source language is required.

## Select the scope and mode

- **Audit** is the default. Report findings without changing files. Do not prepare a subtitle for editing, copy fonts, create caches, or save previews. Write a report file only when requested.
- **Fix** applies when the request authorizes corrections. Correct only confirmed defects within scope. Follow [Corrections and verification](references/corrections.md) before writing. Audit the resulting revision again.

Before file work, read [MCP file operations](../../references/mcp.md). Read [cross-track context](../../references/context.md) when comparing aligned tracks.

For a focused request, check only the requested files, events, intervals, or properties. Inspect nearby events for context. Keep changes inside the selection. For an excerpt, work directly from the supplied material.

For a release check, cover the complete candidate and its required deliverables. Follow the project's delivery requirements. Do not require optional tracks or a separate font directory unless the delivery calls for them.

## Establish the evidence

1. Identify the episode, cut, track, target language, and candidate revision. Distinguish the candidate from the master subtitle and earlier approved revisions.
2. Identify the requested checks and available evidence before assigning a result. Check for the matching video, audio, references, fonts, and delivery package as applicable.
3. Check the available MCP tools. If the server is unavailable, inspect readable inputs without editing. Continue independent checks and state the limits.
4. Keep all findings tied to the revision you inspected. If the file changes during QC, refresh the affected evidence and invalidate stale results.

## Run the checks

Read the references that apply. For a complete release check, cover all applicable areas.

| Area | Procedure |
|---|---|
| File structure, coverage, version comparison, and protected fields | [File integrity](references/integrity.md) |
| Residual language errors, missed text, and continuity | [Content](references/content.md) |
| Timing, audio, visual composition, fonts, and delivery assets | [Playback and delivery](references/playback.md) |
| Authorized local corrections and regression checks | [Corrections and verification](references/corrections.md) |

Use searches and automated results to locate candidates. Verify each issue in context before reporting a defect. Preserve intentional choices. Do not repeat a full translation review or redesign a working composition during QC.

## Report the result

For a report, follow [Findings and verdict](references/report.md). Lead with the result for the requested scope. List remaining defects, missing evidence, and verified fixes separately.

If the user requests only a corrected excerpt, return only that excerpt. Preserve its labels, markers, line breaks, and timing. Keep the verdict and production comments out of subtitle text.

A clean file comparison cannot establish visual quality, translation accuracy, or audio synchronization. Do not extend a sample result to a complete episode. Never publish or distribute the candidate as part of QC.

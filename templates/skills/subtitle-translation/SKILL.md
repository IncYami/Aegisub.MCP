---
name: subtitle-translation
description: Translate anime dialogue, narration, signs, and lyrics into the requested language. Use for an initial subtitle translation, selected events, or unfinished passages. Load the target editorial profile and preserve the master subtitle. Use Aegisub.MCP for file edits. Leave final review, timing, and typesetting to separate tasks.
---

# Translate subtitles

Produce natural, accurate subtitles that preserve character voice and narrative timing. No previous workflow stage is necessary.

If requested, use the [episode Journal](../../references/journal.md) for consequential choices or unresolved readings.

Consult [Project Knowledge](../../references/knowledge.md) for source forms, character voices, and recurring decisions.
Keep proposals provisional. Leave permanent entries unchanged.

## Resolve the request

1. Identify the episode, source material, target language, requested content, and output. Distinguish a working subtitle from a protected master.
2. Use the target language in the request. Otherwise, use the project's declared target. If the target remains ambiguous, ask before translating. Never infer it from the conversation language or the English instructions.
3. Match the language tag to a profile filename. Use the spelling and case of the installed tag. Resolve `../../languages/<language-tag>.md` from the directory that contains this `SKILL.md`. **Read the entire matching profile before drafting.**
4. For example, `pt-BR` selects `../../languages/pt-BR.md`. This path resolves to `.agents/languages/pt-BR.md` in an installed project. In the template tree, it resolves to `templates/languages/pt-BR.md`.
5. If the file is missing, check for an explicit project mapping or a profile the user supplied. Never substitute another locale silently. If no profile applies, report the missing path. Use general conventions only if the request or project permits them. Otherwise, ask which profile to use. Continue work on targets with available profiles.
6. Apply the profile to the translated text. Keep deliberate departures that convey character, genre, or intent. Technical English conventions apply only to these instructions.

For multiple target languages, use a separate profile and output for each target. Work from the same source material.

## Translate the requested scope

Read [Sources and terminology](references/sources.md) to identify which evidence governs each content type. Follow the project's source policy and approved decisions. Never require a specific subtitle provider or source language.

- Before file work, read [MCP file operations](../../references/mcp.md). For supporting tracks, also read [cross-track context](../../references/context.md).
- Follow [Subtitle editing](references/editing.md) before the first write. Keep the source intact unless the user designates it as the working file.
- For a supplied excerpt or a text-only request, return the translation in the requested format. Preserve any IDs, timestamps, speaker labels, numbered markers, and line breaks, including `\N`. Keep emphasis on the corresponding words. Do not create a subtitle file or require a server.
- For selections, use adjacent events as context only. For unfinished work, identify confirmed gaps before editing. Leave completed translations intact.
- Apply [Dialogue, signs, and songs](references/translation.md) to the requested content. Translate complete thoughts across the existing cuts. Keep each speaker, fact, and reveal in its intended interval.
- If viewer notes are requested, propose only significant losses. Give the passage, evidence, and point to explain.
  Leave approval to semantic or full review. Return candidates directly when no Journal is requested.

## Check the result

Check the selected dialogue, signs, and songs for missing clauses, accidental duplicates, unfinished text, and visible placeholders.
Check intentional foreign text and approved omissions before flagging a defect. Verify each reveal across adjacent events.

1. Read continuous scenes in the target language. Check voice, natural phrasing, punctuation, and reading effort against the editorial profile.
2. Compare the result with the source. Check negation, certainty, names, repeated motifs, and the order of reveals.
3. Check continuity across batches. Compare related dialogue, signs, and lyrics without erasing intentional differences.
4. For file edits, complete the coverage and structure checks in [Subtitle editing](references/editing.md).
5. Deliver the translated excerpt or identify the working subtitle and any notes. Report unresolved items and checks you could not perform. Do not mark the translation as reviewed or publish it.

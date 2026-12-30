# Content checks

## Load the appropriate conventions

For language checks, resolve the target from the request or project. For multiple languages, check each track with its own profile.

Read the complete profile at `../../languages/<language-tag>.md` relative to the directory containing `SKILL.md`. For example, `pt-BR` selects `../../languages/pt-BR.md`. Check project mappings and supplied profiles if necessary. Do not silently substitute another locale.

If a profile is missing, report the limitation. Continue objective checks and any checks supported by explicit project rules. A technical-only audit needs no language profile.

Use approved terminology, names, character conventions, and the project's source policy. Apply technical English writing rules only to instructions.

## Identify missing or unintended text

1. Read the complete requested sequence, including boundaries between batches. Check dialogue, narration, signs, titles, credits, and lyrics according to the track's purpose.
2. Use `list_events` with `query` and `query_regex: false` for a case-insensitive substring. Set `query_regex: true` only for a regular expression. Inspect raw fields separately when necessary. Look for provisional wording, production comments, replacement characters, malformed escapes, or numbered markers visible to the audience.
3. Distinguish the placeholders that MCP displays for internal tags from literal characters in the file. Inspect `raw_text` and the rendered output where necessary.
4. Compare possible untranslated text with its source and approved exceptions. Check names, code-switching, intentional foreign text, retained song tracks, and labels before reporting an omission.
5. Use `list_text_groups` to locate repeated text. A repeated cue can be a refrain, a deliberate echo, or part of a layered sign. Check the scene before treating it as a duplicate.
6. Check for missing clauses and repeated context across cuts. Compare timing and speakers. A translated sentence can span several events.

## Check the final reading

- Check conspicuous errors in grammar, punctuation, spelling, line continuity, character voice, and approved terms. Preserve acceptable alternatives.
- Check negation, speaker identity, quantities, units, uncertainty, and the order of reveals where source evidence exists. Give special attention to recent edits and text shortened for visual fit.
- Compare related dialogue and signs. Preserve differences in formality or specificity that reflect the source. Do not expand a short name solely to match a glossary heading.
- For an ambiguous source match, use `contexts` with `name` and `path`. Use `get_event` with `diagnose_context: true` when needed. Nearby speech cannot establish the text on screen.
- Check reading effort at playback speed. Consider concurrent text, image complexity, and intentional pauses. Treat length and reading speed as signals unless a delivery specification sets a limit.

If the source is unavailable, identify the limits of the meaning check. Refer recurring interpretation problems or broad stylistic problems for review. Never use QC to rewrite every natural line in a preferred style.

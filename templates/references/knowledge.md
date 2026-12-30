# Project Knowledge — OKF 0.3

Treat each language directory as an Open Knowledge Format (OKF) 0.3 bundle.
Preserve the root index metadata, unknown fields, and concept types. Keep references inside the bundle when possible.
Use the same Aegisub.MCP server for subtitle operations and OKF tools. Both OKF tools are read-only.

Use Project Knowledge for approved choices that affect multiple scenes or future episodes.
Use the [episode Journal](journal.md) for local choices, proposals, and unresolved questions.
Keep source priorities and delivery settings in the project instructions. Use the editorial profile for general language rules.

## Find applicable entries

1. Identify the requested target language, source track, series, cut, and narrative point.
2. Use `.agents/knowledge/<language-tag>/` at the project root. Use the requested language even when the default differs.
3. Call `search_okf` with the absolute language directory as `bundle_path` and a literal `query`.
   Search names, spellings, readings, and source forms separately. Page through matches with `offset` and `limit`.
   Check the status, file, line, and surrounding context. Only use stable entries. If MCP is unavailable, use targeted local reads.
   Read the matching section, including restrictions and exceptions. Avoid loading unrelated episodes.
4. Check the source language, speaker, addressee, referent, and scope. Do not reveal later names or relationships early.
5. If files are missing or empty, continue with available evidence. Do not substitute another target language.
   If the project designates an existing collection, follow that collection until an authorized migration.

## Choose the record

| File | Keep | Check |
| --- | --- | --- |
| `glossary.md` | Approved source forms and their target equivalents | Exact form, sense, language, and scope |
| `characters.md` | Recurring speech patterns and forms of address | Speaker, situation, relationship, and first applicable scene |
| `decisions.md` | Recurring adaptations, exceptions, and reasons | Conditions, superseded rules, and affected scope |

Use the target language for entries. Preserve source text, language tags, identifiers, and the document's `type` header.
Keep one authoritative entry for each choice. Refer to it from related records instead of copying it.

### Glossary

Use one row per source form and source language. Record each approved alias, reading, romanization, or irregular plural explicitly.
Use a language tag such as `ja`, `ja-Latn`, or `en`. Escape a literal table separator as `\|`.
Keep meaningful case, punctuation, and spelling. A partial search match does not authorize a substitution.
For example, a mapping from “West Academy” to “Academia Oeste” does not authorize expanding “West” to the full school name.
Give the short form its own row when approved. Apply normal grammatical inflection without adding missing titles or qualifiers.

### Scope and conflicts

Use `series` for a project-wide choice. For a restricted choice, identify the season, arc, episode range, cut, or speaker.
Name the parent season when arc or episode names can repeat.
Check overlapping scopes, including series rules that apply within an arc.
Use a specific exception only when its conditions and override are explicit.
If competing entries still apply, report the conflict. Do not silently choose the newest entry.

## Validate the bundle

Call `validate_okf` with the same `bundle_path` before using changed records and after approved edits.
Check errors and warnings separately. A valid OKF structure can still contain contradictory glossary entries.
Resolve conflicting terms before use. Report unresolved issues and continue independent work.
Keep the three original concept types and the six glossary column headings from the template. Use `season/arc` for nested scopes.
If a check is unavailable, report the gap. Never claim validation from a search result.

## Approve and maintain entries

- For previews, reports, audits, and text-only requests, leave all files intact. Report proposed changes in the response.
- During production, record provisional choices in the Journal. Mark a missing decision as an open issue.
- Promote a recurring choice only during authorized semantic or full review with adequate evidence, or after explicit user approval.
  An approved viewer note alone does not approve a series rule.
- Before writing, reread the affected section. Check for aliases, duplicate rows, scope conflicts, and concurrent edits.
  Preserve manual changes. If the source is ambiguous, defer the decision.
- Record the approval source and a stable locator, such as the episode, cut, timestamp, and Journal ID.
  If no Journal exists, use the supplied evidence. Never invent an approval or require an earlier skill.
- Verify the saved entry and its links. Record the promotion or reversal in the applicable Journal during production.
  Preserve the reason for a replacement without leaving two active rules.
- If a document grows large, keep it as the entry point. Link to topic files within the same language directory.
  Follow the same approval rules in each file. Leave legacy records intact until the project verifies a migration.

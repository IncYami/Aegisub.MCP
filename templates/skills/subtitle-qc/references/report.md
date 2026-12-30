# Findings and verdict

Report the result for the inspected revision and requested scope. Use the user's language or the project's report convention. Keep production findings outside the subtitle.

## Classify the evidence

- **Blocking defect** — A confirmed problem prevents the intended delivery or violates a required condition. Examples include a wrong episode, a missing required track, unreadable essential text, or a material change in meaning.
- **Other defect** — A confirmed issue with limited impact, such as an isolated spelling error. Apply the project's delivery criteria when deciding whether it blocks release.
- **Unverified** — Evidence is missing, ambiguous, stale, or incomplete. State what would settle the question. Do not present a suspected problem as a confirmed defect.
- **Intentional or acceptable** — Preserve it. Mention the case only if it explains an apparent discrepancy.

Judge impact in context. A single missing decimal point can matter more than many harmless style differences. Group repeated symptoms by cause. Keep enough locations to reproduce every affected case.

## Decide the result

Apply the first matching row. Use the project's equivalent labels when specified.

| Result | Condition |
|---|---|
| `FAIL` | At least one confirmed blocking defect remains. Also list any incomplete checks. |
| `INCOMPLETE` | No known blocker remains, but a required check lacks evidence or coverage. |
| `PASS WITH FINDINGS` | All required checks are complete. Only nonblocking defects remain. |
| `PASS` | All required checks are complete and no confirmed defect remains. |

Use the user's scope and project criteria to identify required checks. For an unrestricted release check, include file integrity, content, timing, playback, and any required package assets. For a file-only request, qualify the result as file-only. A clean sample cannot clear the rest of the episode.

Recalculate the verdict after verified fixes. A proposed correction remains open. If a fix needs a new playback check, do not reuse an older render.

## Keep the report actionable

1. Give the verdict, scope, filename or track, and inspected revision when available.
2. List open defects in order of impact. Give the event ID or timestamp, observed issue, evidence, consequence, and recommended action.
3. State coverage for each relevant area. Distinguish complete checks, samples, missing evidence, and excluded tasks. Give counts or time ranges where possible.
4. Separate verified fixes from proposals and pending rechecks. Identify the resulting revision. After each authorized batch, update the Journal with verified fixes and unresolved delivery issues. Keep audits read-only.
5. If no defect is confirmed, say so. Preserve any limitations in the verdict. Do not invent findings to fill a template.

Example for a full release check with no media available.

> **INCOMPLETE** — Episode 04, dialogue track. All 318 events passed the file comparison. No text defect was confirmed. Audio synchronization and rendered playback remain unchecked because the matching video was unavailable.

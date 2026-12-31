---
name: subtitle-typesetting
description: Compose, adapt, or run visual QC on ASS signs, titles, lyrics, and positioned dialogue. Use for visual matching, translated text fit, local font choices, placement, layers, motion, and effects. Use Aegisub.MCP for ASS edits. Leave translation, global style setup, and general dialogue timing to separate tasks.
---

# Typeset subtitles

Match the function and appearance of the on-screen element. Keep the approved wording readable throughout the shot. Work with any project, language, or existing ASS style. No previous skill is required.

If requested, use the [episode Journal](../../references/journal.md) for visual decisions or pending render checks.
For inspections, proposals, and previews, leave files intact.

Use [Project Knowledge](../../references/knowledge.md) to check approved sign text and recurring visual decisions.
Report conflicts. Leave permanent entries unchanged.

## Select the task

- **Inspect** — Identify visual issues and propose corrections. For read-only work, do not register files for edits, collect fonts, or change subtitles.
- **Adapt** — Fit approved text to an existing composition. Preserve working effects and layout unless the new text requires a change.
- **Create** — Build a composition from approved wording, a reference, and a time interval. Add events only when the task and project permit them.
- **Repair** — Correct a specific defect such as clipping, drift, an incorrect font, or a collision. Keep unrelated elements intact.

Before file work, read [MCP file operations](../../references/mcp.md), then use the [typesetting workflow](references/files.md). Read [cross-track context](../../references/context.md) when aligning subtitle tracks. For an ASS excerpt, return the requested tags or revised events directly. If the user requests only a proposal, do not apply it.

Use uppercase for visible sign text and titles before measuring them. Apply this rule to new and adapted signs.
Preserve accents, punctuation, ASS escapes, override tags, font names, and vector paths. Keep dialogue and lyrics in their approved case.
When you translate a master sign, retain its composition. Check the width again after conversion.

For translation alone, keep the master composition. Do not run automatic fitting.
For new signs, use [local detection and fitting](references/files.md#fit-a-new-sign). Verify the selected region before applying changes. For static gradients and textures, [check all mask layers](references/files.md#cover-source-lettering). For simultaneous static signs that need masks, [plan the batch](references/files.md#plan-static-signs-in-one-call). [Select an approved family](references/files.md#select-an-approved-family). To keep the original visible, [place text near the original](references/files.md#place-text-near-the-original). Check the area, color, weight, and blur against the picture. For related labels without masks, [fit the group](references/files.md#fit-a-group-of-labels) at one font size. For recurring signs, [match a composed reference](references/files.md#match-a-recurring-sign). For motion in a single shot, follow [tracking](references/files.md#track-a-new-moving-sign).

## Establish the evidence

1. Identify the working ASS, the selected events, and any protected master. Check project rules for timing, event count, order, styles, and line breaks.
2. Match the video cut, offset, and display geometry. Identify the element in the image. A nearby dialogue cue cannot establish the sign's wording or location.
3. Inspect the complete composition. Include simultaneous dialogue, masks, shadows, repeated layers, adjacent shots, and events outside the selection. Treat unselected events as context only.
4. Check the available evidence. With a still image, assess only the visible state. Without a reference image, use the existing composition or explicit specifications. Do not invent measurements or claim a visual match.

## Compose the scene

- Use [Composition](references/composition.md) for anchors, typography, fit, contrast, and placement.
- Check [local fonts and collisions](references/files.md#check-local-fonts-and-collisions) before fitting a sign. Verify the result with the same font folder.
- Use [Layers and effects](references/effects.md) for overlapping components, clipping, perspective, motion, karaoke, and gradients.
- Preserve the approved wording, punctuation, spelling, and reading order. Follow the writing direction and shaping requirements of the script. If a shorter translation is necessary, flag the affected event for editorial review.
- Keep the master timing and the project's event structure by default. Limit authorized timing changes to the selected visual effect. Leave script-wide properties, style definitions, and dialogue synchronization to technical preparation.
- Test one representative occurrence before you repeat a design. Recheck the geometry and timing of each occurrence.

## Verify and deliver

For visual QC, check the rendered text at entry, during motion, and at exit on the matching video.
Check contrast, clipping, masks, collisions between signs, and font substitutions.
Ignore overlap with dialogue. Do not report it or change either event.
When only a still or a neutral background is available, identify what remains unverified.

Follow [Verification](references/verification.md) after each batch. Check the exact file changes separately from the rendered appearance. Recheck any frame that an edit invalidates.

Report the working file or excerpt, affected IDs and intervals, applied changes, and remaining issues. Separate proposals from completed edits. Identify the renderer and samples you actually checked. If visual evidence is incomplete, specify what still needs inspection.

# ASS styles

Follow the project conventions. Use the three styles below for new scripts that request this profile or for an explicit migration. Preserve an existing master subtitle, including one that uses only `Default` with local override tags.

## Base settings at 1920×1080

| Style | Purpose | Family and weight | Size | Outline | Shadow | Alignment | Margins L/R/V |
|---|---|---|---:|---:|---:|---:|---|
| `Default` | Dialogue, thoughts, and narration | Lato Bold | 80 | 3.75 | 2.25 | 2 | 120/120/60 |
| `Song` | Opening, ending, and insert songs | Lato Bold | 70 | 3.25 | 1.5 | 8 | 100/100/50 |
| `Sign` | Neutral base for on-screen text | Lato Regular | 60 | 0 | 0 | 5 | 0/0/0 |

Set `Fontname` to `Lato`. Set `Bold` to `-1` for bold or `0` for regular.

| Field | Starting value |
|---|---|
| `PrimaryColour` | `&H00F8F8F8` |
| `SecondaryColour` | `&H000000FF` |
| `OutlineColour` | `&H00000000` |
| `BackColour` | `&H96000000` |
| `BorderStyle` and `Encoding` | `1` |
| `ScaleX` and `ScaleY` | `100` |
| `Spacing`, `Angle`, `Italic`, `Underline`, `StrikeOut` | `0` |

For new scripts at other resolutions, scale the font size, outline, shadow, and vertical margin by `PlayResY / 1080`. Scale the horizontal margins by `PlayResX / 1920`. Round sizes and margins to integers. Round outline and shadow values to two decimal places. Use a decimal point in ASS.

Check the result against the video. A top-aligned song can overlap credits. A centered sign without an outline requires individual visual composition. Check [font coverage](fonts.md) before delivery.

## Optional styles

- Use `Default-Alt` for recurring simultaneous dialogue that needs a different appearance.
- Use `Song-JP` and `Song-Romaji` for separate lyric tracks.
- Use `OP` and `ED` when the opening and ending require different designs.
- Use `Title` for recurring titles with a common design.

Avoid separate styles for each sign. Use local override tags for individual visual details.

## Migration

1. Inspect style definitions, event assignments, and resets such as `\r` and `\rName`. A base style change can affect position, font, or color even with local overrides.
2. Verify the destination style and its settings in `[V4+ Styles]`. The base `create_ass` template defines only `Default`. To add a style, use `update_ass` with `action: "create"`. Choose `based_on` and supply only changed `fields`. To edit an existing definition, use `action: "update"`.
3. For assignment changes, send only `id` and `style` in each `update_ass_events` patch. Do not send `Text`. An event assignment cannot create a style definition.
4. Check resets, comments, and automation templates before you remove or rename a style. Use `rename` with `new_name` to update the definition, event assignments, and named resets together. Use `delete` only for unused styles. Keep `Default`. Check external automation separately.
5. Compare representative frames for dialogue, overlaps, songs, and signs. Report any visual checks that remain open.

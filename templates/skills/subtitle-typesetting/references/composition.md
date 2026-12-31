# Composition

## Measure the reference

Compare the source image, the existing render, and the intended result at the same timestamp. If possible, view the frame without subtitles first. Identify which elements belong to the video and which come from the ASS.

Mark the usable area, baseline, alignment, foreground obstructions, and nearby text. For a moving object, choose a stable detail on its surface as a reference point.

Use `PlayResX` and `PlayResY` for ASS coordinates. Check the display aspect ratio, layout resolution, and any crop or padding. Exclude player controls and external letterboxing. Preserve black bars that belong to the actual video frame.

For an uncropped, axis-aligned display of the complete frame, map a measured point as follows.

```text
x_ass = (x_display - frame_left) * PlayResX / displayed_frame_width
y_ass = (y_display - frame_top)  * PlayResY / displayed_frame_height
```

For example, a 1280×720 frame starts at screen position (40, 30). A point at (680, 210) maps to (960, 270) in a 1920×1080 script. If the player crops or stretches the image, resolve that transform first.

## Choose the anchor

Match the edge or center that must stay fixed when the translation changes width.

| Reference | Starting point | Check |
|---|---|---|
| Centered plaque or title | `\an5` at the center | Optical balance and spacing on both sides |
| Left-aligned message | `\an7` at the upper left | Padding, line spacing, and the end of the longest line |
| Right-aligned price or score | `\an9` at the upper right | Digit alignment and room for currency or units |
| Baseline near a lower edge | `\an1`, `\an2`, or `\an3` | Descenders and the difference between the box edge and the glyph baseline |

For static placement, use one `\pos(x,y)`. For a manually composed sign, use `\q2` when automatic wrapping would disrupt the design. Inspect both edges because the renderer can now draw beyond the frame.

## Match typography and color

1. Check the actual style and all local overrides. Inspect `\r` and named resets before changing a span.
2. Compare letter shapes, stroke weight, width, spacing, and visible height. Match the printed result rather than relying on nominal font size.
3. Select an [approved family](files.md#select-an-approved-family) that covers all characters. Check accents, combining marks, punctuation, and joined characters. Avoid splitting shaped clusters with individual tags.
4. Match the interior fill first. Sample away from antialiased edges. Then adjust the outline, shadow, transparency, and blur against the same frame.
5. Use ASS override colors in `&HBBGGRR&` order. For example, RGB `#2255AA` becomes `\1c&HAA5522&`. Alpha runs from `&H00&` for opaque to `&HFF&` for transparent.
6. Set local properties only where the base differs from the reference. Preserve inherited values that already work. Check the influence of style resets and transparency on later spans.

Example of a centered static label in a 1920×1080 script. The sample assumes the specified font is available.

```ass
{\an5\pos(960,270)\q2\fnLato\fs72\b1\bord2\shad0\1c&HAA5522&\3c&HFFFFFF&}NORTH EXIT
```

## Fit approved text

- Keep the meaningful anchor fixed. Adjust usable width, font choice, size, and spacing in small steps. Use `\fscx` or `\fscy` only when the result preserves the intended proportions.
- If the project permits a new `\N`, choose a natural boundary. Keep related words together and preserve reading order. A line break can change the height and position of the entire block.
- For messages and lists, align repeated rows and columns. Keep deliberate differences between headings, body text, and small labels.
- For credits and lyrics, check concurrent names, artwork, translated lines, and original-language tracks. Preserve their hierarchy. Keep titles consistent across the series when a project convention exists.
- Prevent collisions between signs only. Keep dialogue and songs out of automatic spacing. Ignore overlaps with dialogue.
- If the translated text still cannot fit legibly, report the available area and the offending text. Leave wording changes to review.

Check the result at normal playback size. A close visual match can still be too difficult to read.

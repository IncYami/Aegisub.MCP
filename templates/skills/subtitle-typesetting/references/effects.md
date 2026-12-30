# Layers and effects

## Treat related events as one composition

Inspect the full time window before filtering by style or layer. Map each component to its function. A single sign can use a background mask, shadow, outline, fill, and highlight in separate events.

- Lower `Layer` values render behind higher values. Check the layer and event order of every component. Preserve the order of components on the same layer. Do not rely on automatic collision handling across layers.
- Check the start and end of every component. Look for a flash when one component appears early or disappears late.
- If you move a sign, check all dependent positions, motion endpoints, rotation origins, and clips. Never move only the fill when the shadow also needs to move.
- If a required component is protected or outside the selection, preserve the composition. Describe the dependency before proposing a partial change.
- Prefer existing masks. A clip limits where the subtitle renders. It cannot remove lettering from the underlying video. Avoid opaque patches over moving textures or foreground objects.

## Rotation, perspective, and clipping

Start with the anchor and baseline. Use `\frz` for rotation in the image plane. Adjust `\frx`, `\fry`, `\fax`, or `\fay` only when the surface requires it. Check all four corners after each adjustment. A single rotation cannot match every perspective.

Without `\org`, rotation follows the placement anchor. Use a fixed `\org(x,y)` only for a measured pivot. Check its effect throughout the shot.

Use `\clip` for the visible region or `\iclip` for an excluded region. Keep one clipping method per event. Check the clip against the frame coordinates when the text moves. A fixed clip can hide moving letters.

You can animate a rectangular clip with `\t`. Do not animate a vector clip with `\t`. If the effect needs separate events, check structural permissions first. Preserve existing drawing events when the server cannot edit them safely.

## Motion and transitions

Measure at least the first, middle, and last visible frames. Use additional samples at changes of direction, speed, scale, or occlusion.

- Use one `\pos` or one `\move` per event. Replace the existing placement tag when switching methods.
- Use `\move(x1,y1,x2,y2,t1,t2)` for a straight path at constant speed. Times are milliseconds from the event start. The anchor stays at the first position before `t1` and at the last position after `t2`.
- For controlled scale or color changes, set the initial properties before `\t(t1,t2,tags)`. Use only properties that support interpolation. Keep font selection, alignment, and position outside the transform.
- Use `\fad` for a simple entrance and exit or `\fade` for a multi-stage alpha change. Do not combine them. Match the duration to the visible source.
- For nonlinear motion, preserve an existing tracked sequence. If a new sequence is necessary, propose segments at measured changes. Add segments only when the task permits new events. Verify continuity after ASS timestamp rounding.

Example for a two-second event. The anchor travels from (480, 540) to (1440, 540) between 250 and 1750 ms. It reaches (960, 540) at 1000 ms.

```ass
{\an5\move(480,540,1440,540,250,1750)\q2\fnArial\fs64\bord2\shad0\fscx100\fscy100\t(250,1750,\fscx110\fscy110)}PLATFORM 2
```

## Gradients and karaoke

- Inspect repeated inline blocks before editing an effect. Preserve the relationship between the fill, edge colors, alpha values, and animation phases.
- For an authorized wording replacement in a supported gradient, use the [visible-text workflow](files.md). The server can interpolate supported numeric, color, and alpha tags across a different character count.
- Animated gradient reconstruction requires compatible per-character transforms with matching timing and tag names. An inherited initial color must resolve from the style. Inspect the rebuilt stops and motion.
- Do not treat animated lettering as a simple gradient merely because it has one tag block per character. Preserve unsupported effects and report the limitation.
- Karaoke durations in `\k`, `\K`, `\kf`, and `\ko` use centiseconds. Preserve syllable boundaries, highlight order, and timing. Do not redistribute syllables to fit a new phrase without a separate timing request.

For tag behavior, consult the [Aegisub override tag manual](https://aegisub.org/docs/latest/ass_tags/) and the [libass ASS format guide](https://github.com/libass/libass/wiki/ASS-File-Format-Guide).

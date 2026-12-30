# Script properties

## New ASS files

Use one `[Script Info]` section. Use the available title and episode identifier for `Title`. Omit empty credits.

This example assumes a 1920×1080 display and limited-range BT.709 video.

```ass
[Script Info]
Title: Example - 01
ScriptType: v4.00+
WrapStyle: 0
ScaledBorderAndShadow: yes
YCbCr Matrix: TV.709
PlayResX: 1920
PlayResY: 1080
LayoutResX: 1920
LayoutResY: 1080
```

- Use `v4.00+` for ASS with `[V4+ Styles]`. Preserve other formats unless the user requests conversion.
- Use `WrapStyle: 0` for balanced automatic wrapping. `\N` always forces a line break. The effect of `\n` depends on the wrapping mode. A manually composed sign can use `\q2` locally. Keep automatic wrapping for the rest of the script.
- Set `ScaledBorderAndShadow: yes` to scale outlines and shadows with the script.
- Set `LayoutResX` and `LayoutResY` to the native display dimensions. Account for pixel aspect ratio. A 720×576 anamorphic video with a 16:9 display ratio can require 1024×576.
- For new scripts, use these display dimensions for `PlayResX` and `PlayResY`. They define the ASS coordinate system.

## Color matrix

Check the video matrix and range. Do not infer the matrix from resolution or color primaries.

| Confirmed matrix | Limited range | Full range |
|---|---|---|
| BT.709 | `TV.709` | `PC.709` |
| BT.601 | `TV.601` | `PC.601` |
| Other known matrix | `None` | `None` |

If the necessary metadata is missing or inconsistent, report the uncertainty. Distinguish a generator default from a verified value.

## Existing files

Preserve original metadata and credits. The following fields record information only.

- `Title`, `Original Script`, `Original Translation`, `Original Editing`
- `Original Timing`, `Synch Point`, `Script Updated By`, `Update Details`

Do not invent credits or use these fields to adjust timing.

If the display aspect ratio stays the same, keep the original script coordinates and layout. If a migration requires missing layout data, check the original video dimensions.

A header edit alone cannot rescale coordinates, drawings, margins, clips, and transforms. If the aspect ratio changes, plan a separate conversion. Inspect the rendered result. Keep the original if you cannot verify a safe conversion.

Before you change the color matrix, check the original video and reference colors. Manual color adjustments can affect the result. Check borders and shadows after global changes.

## Server behavior

`create_ass` accepts `title`, `play_res_x`, and `play_res_y`. Its base template matches layout to PlayRes and sets `YCbCr Matrix: None`. Compare the `script_info` entries from `inspect_ass` with the requested settings. Send changed keys in `update_ass.script_info`. Use string values, including `"0"` for `WrapStyle`. Use `null` to remove an obsolete credit. Verify both axes after a resolution change.

For compatibility details, see the [libass ASS format guide](https://github.com/libass/libass/wiki/ASS-File-Format-Guide) and [Aegisub script properties](https://aegisub.org/docs/latest/properties/).

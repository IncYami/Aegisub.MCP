# Fonts and delivery

Follow the [style settings](styles.md) and the project conventions. Preserve existing families and variants unless the user requests a change. Leave the final visual design of each sign to typesetting.

## Audit without copying

1. Inspect the font families in `[V4+ Styles]`. Check local changes from `\fn`, `\b`, `\i`, `\r`, and `\rName`. Include songs, secondary languages, and special characters.
2. Distinguish declared fonts, installed fonts, and fonts that the renderer actually uses. If you cannot verify coverage, report the declared families and the limit of the check.
3. Check representative accents, punctuation, symbols, kana, and kanji when present. After a fallback or substitution, check width, line breaks, and placement again.
4. If the schema supports `dry_run`, call `collect_fonts` with `ass_path` and `dry_run: true`.
   Check `warnings`, `files`, and `would_copy`. Verify actual rendering separately. Otherwise, skip the tool during audits.

## Approved sign families

Use this list for new signs. If the project defines its own list, use that list instead.
Keep existing master fonts when you translate an approved composition.

| Visual use | Family |
|---|---|
| Neutral labels and body text | Lato |
| Latin serif text and documents | Tinos |
| Condensed headings | Teko |
| Short, heavy headlines | Caacupe One |
| Casual handwriting | Indie Flower |
| Comic lettering and speech bubbles | Comic Relief |
| Bold felt-tip lettering | Permanent Marker |
| Fixed-width interfaces | Roboto Mono |
| Japanese sans serif | Noto Sans JP |
| Japanese serif | Shippori Mincho B1 |

Select a short list for the script and design. Use family names without weight suffixes.
For example, compare Lato, Tinos, and Teko for printed labels. Use Indie Flower for personal notes.
For serif text in a Latin script, start with Tinos. Use its italic face when needed.
For Japanese or mixed Japanese and Latin text, use Shippori Mincho B1 for a serif design.
For translated Latin lettering that retains a Mincho design, use Shippori Mincho B1.
For thick marker strokes, use Permanent Marker.
Use Teko for condensed headings. Reserve Caacupe One for short, heavy headlines.
Use the family name `Caacupe One` in ASS and `font_candidates`. The display name is Caacupé One.
Check [the family license](https://github.com/google/fonts) before distribution.

For automatic matching, follow [Typesetting](../../subtitle-typesetting/references/files.md#select-an-approved-family).
An installed font or a file in `fonts_dir` does not authorize a new family.

## Shippori Mincho B1 weights

Match the weight to the source lettering. Use one weight for labels with the same visual role.

| Reference lettering | Weight |
|---|---|
| Fine strokes with strong contrast | Regular 400 |
| Intermediate strokes | Medium 500 |
| Heavy strokes | Bold 700 |
| Large, prominent titles with very heavy strokes | ExtraBold 800 |

Pass `Shippori Mincho B1` once in `font_candidates`. Check the selected face in the rendered frame.
Check `font_variant.weight` and `font_variant.postscript_name` against the intended face.
Keep the returned ASS name and bold tag together. For example, `{\fnShippori Mincho B1 ExtraBold\b0}` selects the named ExtraBold face.
A numeric weight alone can select a different face or produce synthetic bold.

## Check local overrides

These ASS fragments illustrate font selection and a temporary style reset.

```ass
{\fnCaacupe One\b0\fs90\bord2.5\shad1.5}SALE
{\fnTinos\fs76\b0}Chapter One
{\fnShippori Mincho B1\b0\fs88}日本語の看板
{\fnIndie Flower}Handwritten note{\rDefault} — dialogue text
```

Use `\rDefault` only when the following text must return to `Default`. A plain `\r` restores the event style. Inspect the raw event and the rendered frame. See the [Aegisub override tag manual](https://aegisub.org/docs/latest/ass_tags/).

## Collect files for delivery

1. After text and typesetting stabilize, call `collect_fonts` with `ass_path`. The default destination is `fonts` beside the ASS file. For a shared directory, set `destination_path` and check each episode.
2. Review missing families, glyphs, and bold or italic variants. Similar family names do not guarantee equal metrics. Report differences between the server and playback environments.
3. Keep the original TTF, OTF, TTC, OTC, and variable font files. Do not convert files, make subsets, split collections, or overwrite existing files. Check redistribution terms before packaging.
4. Report the destination, copied files, and unresolved warnings by family and variant. Include affected characters when available. Collection does not embed fonts in the video or verify the rendered composition.

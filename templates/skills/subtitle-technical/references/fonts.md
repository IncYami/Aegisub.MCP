# Fonts and delivery

Follow the [style settings](styles.md) and the project conventions. Preserve existing families and variants unless the user requests a change. Leave the final visual design of each sign to typesetting.

## Audit without copying

1. Inspect the font families in `[V4+ Styles]`. Check local changes from `\fn`, `\b`, `\i`, `\r`, and `\rName`. Include songs, secondary languages, and special characters.
2. Distinguish declared fonts, installed fonts, and fonts that the renderer actually uses. If you cannot verify coverage, report the declared families and the limit of the check.
3. Check representative accents, punctuation, symbols, kana, and kanji when present. After a fallback or substitution, check width, line breaks, and placement again.
4. If the schema supports `dry_run`, call `collect_fonts` with `ass_path` and `dry_run: true`.
   Check `warnings`, `files`, and `would_copy`. Verify actual rendering separately. Otherwise, skip the tool during audits.

## Select a candidate

Use the table to find a starting point. Match the actual shape, weight, width, and script of the text. Verify the required glyphs in the selected face. A Japanese visual style does not guarantee Japanese glyphs.

| Visual use | Candidate families |
|---|---|
| Dialogue in Latin, Greek, or Cyrillic | Lato |
| Marker lettering | Permanent Marker |
| Handwriting or brush lettering | Caveat, Caveat Brush |
| Book or document text | Tinos |
| High-contrast serif | Playfair Display, Cormorant Garamond |
| Condensed headings | Oswald, Bebas Neue |
| Heavy lettering | Anton, Alfa Slab One |
| Decorative or striped titles | Bungee, Monoton |
| Terminal or interface | Roboto Mono, VT323, Orbitron |
| Japanese handwriting | Yuji Boku, Zen Kurenaido |
| Heavy or rounded Japanese signs | Dela Gothic One, M PLUS Rounded 1c |
| Japanese body text | Noto Sans JP, Noto Serif JP |

Lato lacks Japanese glyphs. For the exact scripts and distribution terms, check the family metadata and license in the [Google Fonts repository](https://github.com/google/fonts). Installing a font on the server does not install it on the playback device.

## Check local overrides

These ASS fragments illustrate font selection and a temporary style reset.

```ass
{\fnPermanent Marker\fs90\bord2.5\shad1.5}SALE
{\fnTinos\fs76\b0}Chapter One
{\fnYuji Boku\fs88}日本語の看板
{\fnCaveat}Handwritten note{\rDefault} — dialogue text
```

Use `\rDefault` only when the following text must return to `Default`. A plain `\r` restores the event style. Inspect the raw event and the rendered frame. See the [Aegisub override tag manual](https://aegisub.org/docs/latest/ass_tags/).

## Collect files for delivery

1. After text and typesetting stabilize, call `collect_fonts` with `ass_path`. The default destination is `fonts` beside the ASS file. For a shared directory, set `destination_path` and check each episode.
2. Review missing families, glyphs, and bold or italic variants. Similar family names do not guarantee equal metrics. Report differences between the server and playback environments.
3. Keep the original TTF, OTF, TTC, OTC, and variable font files. Do not convert files, make subsets, split collections, or overwrite existing files. Check redistribution terms before packaging.
4. Report the destination, copied files, and unresolved warnings by family and variant. Include affected characters when available. Collection does not embed fonts in the video or verify the rendered composition.

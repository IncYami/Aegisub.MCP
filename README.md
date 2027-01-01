# Aegisub MCP

A local MCP server written in Rust for reading and editing ASS `Dialogue` events and simple SRT/WebVTT cues. ASS remains the primary format. The server shows subtitle text to the AI while hiding ASS override blocks. Before editing an existing subtitle in place, it saves the original bytes in a timestamped `.ORIGINAL` file. Each successful edit saves the displaced version in `.autosave`. No persistent intermediate JSON files are needed.

## Code layout

Start in [src/main.rs](src/main.rs) for the stdio entry point. Each top-level module has a directory with a `mod.rs` entry point.

| Where to look | Responsibility |
| --- | --- |
| [mcp](src/mcp/mod.rs) | Adapt tool calls and responses by feature. The server owns the session and the list of files registered for editing. |
| [project](src/project/mod.rs) | Install project instructions, skills, shared references, knowledge templates, and the language profile. `build.rs` indexes the bundled templates. |
| [okf](src/okf/mod.rs) | Discover, search, and validate OKF bundles. See `checks.rs` for format checks and `glossary.rs` for terminology. |
| [subtitle](src/subtitle/mod.rs) | Read documents and events, compare tracks, group text, apply edits, preserve revisions, and audit changes. `timed_text.rs` handles SRT and WebVTT. |
| [subtitle/ass](src/subtitle/ass/mod.rs) | Parse ASS fields, create scripts, import cues, edit events, and manage script properties and styles. |
| [subtitle/automation](src/subtitle/automation/mod.rs) | Detect and rebuild supported character gradients during text edits. |
| [fonts](src/fonts/mod.rs) | Discover installed faces, check glyph coverage, select variants, and collect font files. |
| [video](src/video/mod.rs) | Select frames and render previews with FFmpeg and libass. |
| [timing](src/timing/mod.rs) | Read timecodes and shot boundaries, manage the shared `.keyframes` cache, propose timing changes, and apply reviewed patches. |
| [video timeline](src/video/timeline.rs) | Probe frame timestamps and shot boundaries and manage cached video timelines for timing and temporal typesetting analysis. |
| [typesetting](src/typesetting/mod.rs) | Fit lettering and coordinate sign placement. See `detection/` for regions, `mask/` for coverings, and `motion/` for tracking. |

For example, follow `analyze_typesetting` from [the MCP adapter](src/mcp/typesetting.rs) to [the composition code](src/typesetting/mod.rs). For tracking changes, start in [motion](src/typesetting/motion/mod.rs). For preview output, start in [video/frames.rs](src/video/frames.rs).

## Run

```sh
nix-shell
cargo build
cargo run
```

`cargo run` starts the MCP server over `stdio`. Configure an MCP client to run `target/debug/aegisub-mcp` or `nix-shell --run 'cargo run --quiet'` from this directory. The server reserves stdout for the MCP protocol.

## Install on NixOS without flakes

The `default.nix` package builds the server from `Cargo.lock`, uses the package name and version from `Cargo.toml`, and provides `fc-list` for the `collect_fonts` tool. Add it to a non-flake NixOS configuration:

```nix
{ pkgs, ... }:

let
  aegisubMcpSource = builtins.fetchGit {
    url = "https://github.com/IncYami/Aegisub.MCP.git";
    ref = "main";
  };
in
{
  environment.systemPackages = [
    (pkgs.callPackage (aegisubMcpSource + "/default.nix") {})
  ];
}
```

Apply the configuration with `sudo nixos-rebuild switch`. The installed command is `aegisub-mcp`; point your MCP client at that command and use `stdio` transport. `fetchGit` follows the remote `main` branch, subject to Nix's fetch cache. To pin a known build, add a `rev` containing the full Git commit hash to the `fetchGit` attributes. A local package build can be checked with:

```sh
nix-build -E 'let pkgs = import <nixpkgs> {}; in pkgs.callPackage ./default.nix {}'
```

## Version control

The `main` branch tracks the Rust source, Nix shell, Cargo manifests, documentation, project instructions, and the neutral-named ASS test fixture in `tests/fixtures/sample.ass`. Build output, Nix results, backup and autosave directories, personal `rev.txt`, and root-level subtitle files are ignored. Subtitle files are excluded from Git line-ending normalization so the fixture keeps its original bytes.

Before committing Rust changes, run `nix-shell --run 'cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test'`.

## Available tools

- [`initialize_project`](#initialize-a-project) installs the root `AGENTS.md`, four core skills and optional Notes, shared references, Project Knowledge, and one editorial profile. Pass the absolute `project_path`. The optional `target_language` defaults to `pt-BR`. Set `dry_run` to `true` for a preview.
- `prepare_subtitle`: save an original copy of an existing ASS, SSA, SRT, or WebVTT subtitle before editing it in place. Pass `source_path`. The tool creates `.autosave/` beside the subtitle and saves a file named like `episode.2026-10-08T14-30-15.123456789Z.ORIGINAL.ass`. It returns `editable_path`, `backup_path`, and the current revision. Existing original copies are never overwritten.
- `create_ass`: create an empty `.ass` with a complete base script and style. Pass a new `destination_path` and optionally `title`, `play_res_x`, `play_res_y`, `font_name`, and `font_size`. Existing files are never overwritten. The result includes `working_path` and its initial revision.
- `collect_fonts`: inspect fonts used by an ASS subtitle and copy their installed files. Pass `ass_path` and optionally `destination_path`. By default, it creates a `fonts/` directory beside the ASS. It reads style fonts and inline `\\fn`, `\\b`, and `\\i` overrides, checks glyph coverage with DirectWrite on Windows or Fontconfig on other platforms, and reports missing fonts, glyphs, or requested bold/italic faces in structured warnings. It copies each selected TTF, OTF, TTC, or OTC file unchanged, including variable fonts and collections. Files use organized names such as `Lato-Bold.ttf` or `Inter-Variable.ttf`. Existing files are never overwritten; a content hash is added to the name if a different file already uses it.
- `insert_events_from_source`: insert source events into an ASS working file. Pass `destination_path`, its current `expected_revision`, `source_path`, and one or more `source_ids`. The source may be ASS, SRT, or WebVTT. The source is never changed; all requested events are inserted together or none are inserted.
- `create_ass_events`: create Dialogue events directly in an editable ASS working file. Pass `destination_path`, its current `expected_revision`, and an `events` array. Each event requires `start` and `end` in `h:mm:ss.cc` form plus raw ASS `text`; optional `style` defaults to `Default`, with optional `layer`, `name`, `margin_l`, `margin_r`, `margin_v`, and `effect`. The destination Events `Format:` line controls field order. All entries are validated before any write, and text may include commas, `\\N`, `\\h`, and override tags.
- [`inspect_ass`](#ass-properties-and-styles) reads script properties, global styles, and reference counts without registration.
- [`update_ass`](#ass-properties-and-styles) changes script properties and global styles in one registered ASS file.
- `update_ass_events`: atomically update existing ASS event timing, style, layer, name, margins, effect, or complete raw Text field. Supply `path`, `expected_revision`, and `patches` with event IDs and only the fields to change. Raw Text edits can add or change override tags; escape counts remain protected unless `allow_escape_changes` is set on a patch. Returns exact field changes and an autosave path.
- `delete_ass_events`: remove ASS Dialogue IDs atomically. IDs after the removal are assigned by the new file order.
- `move_ass_event`: move one ASS Dialogue before another ID, or to the end if `before_id` is omitted. Non-Dialogue lines remain in place. Fetch IDs again after a move.
- `restore_ass_version`: restore a complete ASS snapshot from the active subtitle's sibling `.autosave` directory. The displaced active version becomes another autosave.
- `audit_subtitle`: compare two exact ASS revisions without writing. Supply paths and both expected hashes, optionally a policy for allowed fields/IDs or structural changes. Returns paginated field differences, an `unchanged_text_count` summary, and changes outside Dialogue lines; pass `include_unchanged_ids` to list the unchanged Text IDs. The default policy allows only Text edits; tag changes need explicit allowance. Event identity after mixed insertion, deletion, and reordering may be indeterminate.
- `list_events`: paginate ASS events or SRT/WebVTT cues and search visible text. The query is a case-insensitive substring; set `query_regex` to treat it as a case-insensitive regular expression. Filter by overlapping time range in milliseconds, style, ASS layer, or `text`/`drawing` kind; optionally return raw text in the window. `changed_since_path` and `changed_since_revision` compare event positions when counts stay equal; exact reorders are rejected. Use `audit_subtitle` when event identity is uncertain.
- `list_text_groups`: paginate exact visible-text groups across an entire ASS, SRT, or WebVTT file. Each distinct text appears once, including single occurrences. Members retain their IDs, times, and styles; grouping ignores ASS override tags and does not require nearby lines. The query is a case-insensitive substring; set `query_regex` to treat it as a case-insensitive regular expression. The result indicates whether one translation can be applied automatically to every member.
- `get_event`: read an event or cue by its 1-based ID. Source text is returned only with `include_raw: true`. With context tracks, `diagnose_context: true` reports candidate IDs withheld by ambiguous or insufficient temporal matching.
- `replace_text_group`: apply one translation to every occurrence returned in a text group. Pass `path`, `group_id`, `source_text`, `translated_text`, and `expected_revision` from `list_text_groups`. All edits are validated and written atomically to a registered editable subtitle. Leading and trailing ASS tags are preserved; supported per-character gradients are rebuilt. Groups with internal tags that need a translated position are returned for review but cannot be applied automatically.
- `replace_text`: replace visible text using the revision returned by a read. In ASS, internal override blocks appear as `{1}`, `{2}`, etc.; keep each marker once and in the same order. For supported per-character gradients, the tool interpolates tags automatically. Plain SRT/WebVTT cues can contain multiple text lines.
- `replace_segment`: replace one unique piece of text inside an event or cue without resending its full text. It requires `path`, `id`, `expected_revision`, `old_text`, and `new_text`. In regular ASS events, the matched text must stay within one visible text segment and cannot cross an override block. Supported gradients are rebuilt after replacement. Repeated matches are rejected.
- `replace_text_batch`: validate and replace several events or cues in one file under one revision. If any edit fails, the file is left untouched. Duplicate IDs are rejected.
- [`render_frames`](#visual-preview-and-sign-fitting) samples video, transparent subtitles, or the full composition.
- [`analyze_typesetting`](#visual-preview-and-sign-fitting) measures a sign or proposes placement inside a supplied rectangle.
- `analyze_timing`: read-only analysis of ASS, SRT, or WebVTT timing against frame timestamps and shot boundaries. Accepts `fps`, `frame_times_ms`, `timecodes_path`, or `video_path` (which probes frame timestamps with `ffprobe` and detects shot boundaries with `ffmpeg` using `scene_threshold`, caching results in a sibling `.keyframes/` directory as `# keyframe format v1` and `# timecode format v2` files). Proposes frame-accurate shot-boundary snaps and short-gap closing using Aegisub midpoint rounding while skipping drawings, karaoke, transforms, and non-matching styles.
- `apply_timing`: atomically apply reviewed timing proposals (`id`, `start`, `end`) to a registered editable ASS subtitle prepared by `prepare_subtitle` or `create_ass`. Validates `expected_revision` and every timing patch before writing an autosave.

To edit an existing subtitle, call `prepare_subtitle` and use its `editable_path` for subsequent operations. The original path remains the active subtitle; its pre-edit contents are preserved in `backup_path`. To start a blank ASS project, call `create_ass` and use its `working_path`. After a server restart, call `prepare_subtitle` again before editing an existing file; this creates another dated original copy of its current contents. Files inside `.autosave` cannot be prepared for editing.

Each successful text edit or event import returns `autosave_path`. The file at that path is the complete subtitle version displaced by the edit, named like `.autosave/episode.2026-10-08T14-35-02.456789123Z.AUTOSAVE.ass`. The active subtitle contains the new version. Autosaves are created for both prepared subtitles and newly created ASS working files; existing autosaves are never overwritten. An interprocess lock serializes MCP writes to one subtitle. Autosaves do not expire automatically.

Linux exchanges the two files with `renameat2`. Windows uses [`ReplaceFileW`](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew) to keep the displaced file as a backup. The server flushes file contents on both platforms. Directory synchronization applies only on Unix.

If another program changes the subtitle during an edit, the server checks the displaced revision and reports a conflict. When safe, it restores the external version and retains the proposed edit. If recovery fails, inspect the paths in the error before retrying. On Windows, close applications that block file replacement before trying again.

## Creating an ASS base

Call `create_ass` with a new output path. No source subtitle is required:

```json
{
  "destination_path": "/path/to/translation.pt-BR.ass",
  "title": "Translation",
  "play_res_x": 1920,
  "play_res_y": 1080
}
```

The base ASS contains `[Script Info]`, `[V4+ Styles]`, and `[Events]`, with no `Dialogue` events. Its default title is `Untitled` and default script resolution is 1920×1080; set both resolution fields to the video's native dimensions when known. At 1920×1080, the exact `Default` style fields are:

```ass
Style: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1
```

This gives near-white bold text, a black 3.75-pixel outline, a partially transparent black shadow offset by 2.25 pixels, bottom-center alignment, and 120/120/60 margins. Font size, outline, shadow, and margins scale with script resolution; `font_name` and `font_size` can be overridden during creation. `Outline` and `Shadow` remain decimal values in the generated file. The script declares `ScaledBorderAndShadow: yes` and `YCbCr Matrix: None`; adjust the matrix when the video's color matrix is known.

Lato is the default for the translated subtitle. It is available from [Google Fonts](https://fonts.google.com/specimen/Lato) under the SIL Open Font License. Its [published character sets](https://github.com/google/fonts/blob/main/ofl/lato/METADATA.pb) cover Latin, Greek, and Cyrillic, but not Japanese. Japanese text imported during translation may be shown through the renderer's installed CJK font fallback, such as [Noto Sans CJK JP](https://github.com/notofonts/noto-cjk); this depends on the viewer's fonts and is not encoded as a second style in the ASS. Install Lato for predictable final rendering and a CJK font if you need to preview untranslated Japanese cues. Use `font_name` to choose a different primary font for another target language. Creating the ASS does not download or embed font files.

## ASS properties and styles

Call `inspect_ass` with `path`. Check `script_info`, `styles`, `dependencies`, `malformed`, `missing_styles`, and `duplicate_styles`.
Use UTF-8 ASS files with LF or CRLF line endings. For edits, use one Script Info section and one V4+ Styles section.

Register the file with `prepare_subtitle` or use a file from `create_ass`. Send the current revision to `update_ass`.

```json
{
  "path": "episode.ass",
  "expected_revision": "<current revision>",
  "script_info": {"Title": "Episode 01", "WrapStyle": "0", "YCbCr Matrix": "TV.709"},
  "styles": [
    {"action": "update", "name": "Default", "fields": {"Fontname": "Lato", "Fontsize": "80"}},
    {"action": "create", "name": "Sign", "based_on": "Default", "fields": {"Alignment": "8"}}
  ]
}
```

Use ASS strings for values. Set an optional property to `null` to remove it. Resolution changes do not rescale events or styles.
Actions run in order. If you omit `based_on`, the server copies `Default`.
Use `rename` with `name` and `new_name` to update Dialogue, Comment, and named override resets together.
Use `delete` with `name` only for unused styles. Keep `Default`. Check external automation separately.
Invalid actions reject the batch. A successful batch returns the new revision and one autosave path.

## Initialize a project

Call `initialize_project` with the project directory on the server. Omit the `.agents` suffix. The following example previews the installation.

```json
{
  "project_path": "/home/user/Anime/Example",
  "target_language": "pt-BR",
  "dry_run": true
}
```

To install the files, omit `dry_run` or set it to `false`. The tool creates missing directories, including the project root. It installs each skill with its references and interface metadata under `.agents/skills/`. It writes the selected editorial profile to `.agents/languages/<language-tag>.md`. Server startup alone does not install files.

After installing the skills and profile, the tool creates `AGENTS.md` in the project root. The [project template](templates/AGENTS.md.in) uses the selected language as the project default. It links to the editorial profile and each skill. It explains how to select an independent task or coordinate a complete delivery. Add series-specific sources, terminology, and delivery rules to the project copy.

For an existing project, run the same tool to add missing instructions. If `AGENTS.md` already exists, the tool keeps its contents, even when you select another language. Review the existing instructions before changing the project default.

The executable includes the templates. You can run it outside the source tree. This version includes [Brazilian Portuguese](templates/languages/pt-BR.md) as the default and only profile. Language tags ignore ASCII case. An unavailable language returns the supported tags before any writes.

The `agents_md` field reports the status of the root `AGENTS.md`. Its value is `would_create`, `created`, `unchanged`, or `preserved`. The four lists below contain only paths relative to `.agents/`.

| Field | Meaning |
| --- | --- |
| `would_create` | Missing files in a preview. A preview creates no directories or files. |
| `created` | Files installed by this call. |
| `unchanged` | Files that already match the bundled templates. |
| `preserved` | Existing files with different contents. Review these manually before adopting template changes. |

Run the tool again to restore missing files. It preserves existing files, subtitles, and unrelated skills. Use a direct directory path without links, junctions, `..`, `.agents`, or `.autosave`. The tool checks the layout before installation. It publishes each complete file separately. If an I/O failure interrupts installation, correct the cause and retry.

To bundle another language, add its editorial profile to `templates/languages/<language-tag>.md` and rebuild the server. For a project-specific language, place the profile directly in `.agents/languages/`.

## Project Knowledge and OKF 0.3

`initialize_project` installs the [shared guide](templates/references/knowledge.md) in `.agents/references/`.
It creates an OKF 0.3 index and three Markdown concepts under `.agents/knowledge/<language-tag>/` for the selected profile.

| File | Purpose |
| --- | --- |
| [index.md](templates/knowledge/index.md.in) | Declare OKF 0.3 and link to the three concepts. |
| [glossary.md](templates/knowledge/glossary.md.in) | Match approved translations to the source form and scope. |
| [characters.md](templates/knowledge/characters.md.in) | Preserve character voices and changes in relationships. |
| [decisions.md](templates/knowledge/decisions.md.in) | Explain recurring rules and exceptions. |

Each language directory is an [Open Knowledge Format 0.3](https://github.com/open-knowledge-format/open-knowledge-format/blob/main/SPEC.md) bundle.
Each concept has a YAML `type` field. No Python runtime or separate server is required.
The initializer installs blank documents. It does not import, validate, or overwrite existing editorial content.
Keep proposals provisional until approved. Use the MCP tools below for local lookups and checks.

For a manual installation, copy the guide and all four templates to the paths above.
Remove the final `.in` extension and replace `{{target_language}}` with the target language tag.
When upgrading, merge updated instructions and skill links into any files reported as preserved.

### Read-only OKF tools

Both tools run inside Aegisub.MCP. Pass an absolute `bundle_path` to the directory for one target language.
For example, use `C:/Anime/Example/.agents/knowledge/pt-BR`. You can also select an existing OKF bundle directly.

| Tool | Other arguments | Result |
| --- | --- | --- |
| `search_okf` | Required literal `query`, optional `offset` (0) and `limit` (20, range 1–100) | Case-insensitive matches in metadata and body lines, ordered by relative path and line. |
| `validate_okf` | None | Checked version, declared bundle version, counts, errors, and warnings. |

Search returns one hit per matching line with a one-based line number, type, status, and excerpt (up to 1,200 characters).
Check `truncated`, `total`, and `skipped`. Only stable entries are candidates for production use.
The tools ignore hidden descendants and links during traversal. Each Markdown file can contain up to 2 MiB, with 32 MiB per bundle.

Validation checks YAML mappings, reserved files, and local links. It resolves paths against the bundle inventory without opening external targets.
Untyped Markdown and missing links generate warnings. Missing indexes are allowed.
`structure_valid` reports structural checks. `valid` also requires the subtitle glossary checks to pass.
Under `.agents/knowledge/<language-tag>/`, the project checks also require the three expected concepts and a matching glossary language.
The glossary checker uses the six template columns. It checks required values, duplicates, and conflicting translations.
Use slash-separated nested scopes. Review warnings about different senses and overlapping scopes manually.
These checks do not certify translation accuracy, compute trust tiers, or execute attested computations.

## Shared subtitle procedures

`initialize_project` installs [MCP operations](templates/references/mcp.md) and [track comparison](templates/references/context.md) under `.agents/references/`.
Read the first guide before subtitle file operations. Use the second guide for supporting tracks and ambiguous time matches.
For existing projects, review preserved files and merge applicable changes into the local skills and project instructions.

## Optional episode Journal

The installer provides a [guide](templates/references/journal.md) and a [blank template](templates/references/journal-template.md).
Create a Journal only when the user or project requests one. Keep decisions, unresolved issues, and requested notes together.
Notes can use a separate approved list. No episode log is required.

## Subtitle skills

Each core skill checks its own output. For a final QC request, follow the project instructions and check only the relevant areas.
Notes is installed by default and runs only on request.
When upgrading, compare preserved instructions with a fresh installation. The installer leaves old QC files and local changes intact.

For manual installation, copy `templates/references/` to `.agents/references/`.
Copy each required directory from `templates/skills/` to `.agents/skills/`. Include its `references/` and `agents/` directories.

- [Subtitle preparation](templates/skills/subtitle-technical/SKILL.md) covers ASS properties, styles, event order, timing, and fonts.
- [Subtitle translation](templates/skills/subtitle-translation/SKILL.md) translates selected events, excerpts, or complete episodes. It reads the editorial profile for the requested target language. It does not require the preparation skill.
- [Subtitle review](templates/skills/subtitle-review/SKILL.md) checks existing translations from any source. Choose `semantic` for accuracy or `editorial` for writing alone. The default `full` mode checks both. Editorial review needs no source track. Each mode supports a report without file changes.
- [Subtitle typesetting](templates/skills/subtitle-typesetting/SKILL.md) covers signs, titles, lyrics, and positioned dialogue. Use it to inspect a composition, fit approved text, or create and repair effects. Check the result with a separate renderer.
- [Subtitle notes](templates/skills/subtitle-notes/SKILL.md) creates or checks a separate SRT track from confirmed review entries. It uses the reviewed passages to time each explanation and leaves the main subtitle intact.

For manual installation, copy the target profile from `templates/languages/` to `.agents/languages/`. Translation, Review, and Notes use this profile. Keep show-specific conventions in your project.

The [style profile](templates/skills/subtitle-technical/references/styles.md) describes `Default`, `Song`, and `Sign`. The [font reference](templates/skills/subtitle-technical/references/fonts.md) covers font selection, local overrides, and coverage checks. The server still creates only `Default`. Assigning a style to an event does not create its definition.

Preserve the original styles, layers, and override tags when you edit a master subtitle. For deliberate changes to raw ASS text, inspect the event with `get_event` and `include_raw: true`. Use `update_ass_events` for the change. Check the result in a renderer.

## Collecting fonts for a project

For a read-only check, pass `dry_run: true` to `collect_fonts`. The server checks coverage without creating directories or copying fonts.
Review `files` and `warnings`. The `would_copy` list contains planned destination paths. Existing identical files need no copy.
Omit `dry_run` or set it to `false` for actual collection.

After the ASS has its final fonts, call `collect_fonts`:

```json
{
  "ass_path": "/path/to/translation.pt-BR.ass",
  "destination_path": "/path/to/project/fonts"
}
```

If you omit the destination, the tool uses `fonts/` beside the ASS file.

- On Windows, the server queries the [DirectWrite system font collection](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritefactory-getsystemfontcollection) for the current user. It needs no Fontconfig installation or `fc-list` executable. Only local font files that the server can read are eligible for collection.
- On other platforms, the server uses `fc-list` from Fontconfig. On NixOS, this includes fonts indexed in the Nix store.

The tool matches the family or full name and checks the requested style and characters. A fallback face cannot satisfy a missing family. The result lists requested fonts, copied files, existing files, and warnings. The tool preserves the original bytes of collections and variable fonts. It does not convert, subset, or embed fonts. Check each font license before distribution.

`create_ass` creates the base document. Use `create_ass_events` to create Dialogue events directly, or pull lines from a Japanese SRT by calling `list_events` on the SRT, then `insert_events_from_source` with the returned cue IDs and the new ASS revision:

```json
{
  "destination_path": "/path/to/translation.pt-BR.ass",
  "expected_revision": "<revision from create_ass>",
  "source_path": "/path/to/source.ja-JP.srt",
  "source_ids": [1, 2, 3]
}
```

The tool copies each cue's timing and text to a new `Dialogue` event using the destination's `Default` style. It converts physical SRT/WebVTT line breaks to ASS `\N` and rounds start times down and end times up to centiseconds. Plain timed-text cues are supported; inline markup and entities are rejected so they are not silently lost. ASS override text is retained, but source styles and other sections are not copied. Events are appended in the requested order. Use the returned revision with `replace_text` or `replace_text_batch` to translate them. The original subtitle stays unchanged and may also be used as a context track.

`list_events` and `get_event` accept optional ASS, SRT, or WebVTT context tracks. The main file may use any of these formats. Example `get_event` arguments:

```json
{
  "path": "/path/to/master.ass",
  "id": 1,
  "contexts": [
    { "name": "ja-JP", "path": "/path/to/japanese.ass" },
    { "name": "old-pt-BR", "path": "/path/to/previous.ass" }
  ],
  "proximity_ms": 500
}
```

Use `include_metadata: true` with either tool to return ASS `metadata` independently of `include_raw`.
The fields are `layer`, `name`, `margin_l`, `margin_r`, `margin_v`, and `effect`. Values are strings or null for absent fields.
SRT and WebVTT cues omit this object.

Each context accepts optional `styles`, `kind`, and signed `offset_ms`. Positive offsets move source events later for matching only.
The default accepts text from all styles without a shift. See [track comparison](templates/references/context.md) for filters and diagnostics.
Check `context_revisions` by track name. Each match identifies its original times, style, kind, and available ASS layer and name.

Alignment accepts matching intervals or substantial overlaps. Without overlap, it uses proximity only when one candidate is clearly closer. Context occurrences remain separate even when their text is identical.

The server preserves all unrelated file bytes, including BOM, line endings, styles, comments, cue identifiers, and attachments. The server prepares the complete replacement before it changes the active subtitle. Edit tools reject unregistered files; an existing subtitle becomes editable only after its backup succeeds. Backups and autosaves use UTC timestamps with nanosecond precision and cannot be edited through the MCP. Non-UTF-8 files, mixed drawing and text replacements, unsupported per-character effects, and ASS edits that remove `\N`, `\n`, or `\h` escapes are rejected. SRT/WebVTT cues with inline markup or character entities are read-only in this initial support; plain cue text is editable. WebVTT files with `X-TIMESTAMP-MAP` are rejected because their cue times require an additional mapping.

Supported gradients use numeric, color, or alpha tags. Animated gradients are editable only when every character has a matching `\t(...)` transform with consistent timing and tag names. Other transform patterns remain read-only.

Gradient reconstruction uses the event style color when the first character has no explicit color tag. If that inherited value cannot be resolved safely, the event is read-only.

## Project status

The server supports direct ASS edits, revision audits, font collection, timing, and the other operations in [Available tools](#available-tools). Editing existing files requires Linux or Windows. Tests that edit the ASS fixture use temporary copies.

### Timing review

Use actual frame timestamps for variable frame rates. Treat each event as a half-open interval `[start, end)`. A codec keyframe alone cannot confirm a cut. Check the proposed boundaries against the video and audio before applying them.

See the [timing procedure](templates/skills/subtitle-technical/references/timing.md) for shot alignment, gap closure, and review. Future work includes confidence estimates for detected cuts and validation on rendered sequences with intentional pauses and overlapping speakers.

### Visual preview and sign fitting

Install FFmpeg with the libass `ass` filter. Put `ffmpeg` and `ffprobe` on PATH. Use local files and installed fonts.
Both tools leave project files intact. They use temporary ASS snapshots and process pixels locally.
With `ass_path`, supply the current `expected_revision` and a script with explicit PlayRes dimensions.

Call `render_frames` with `mode` set to `original` (video), `subtitles` (transparent ASS), or `composite` (both).
Supply `video_path` for video. Select one to six `timestamps_ms` or use `event_ids` for event midpoints.
Event IDs select times. All active events participate in the render.
Video seek time equals subtitle time plus `offset_ms`. Sample times are requests, not measured frame timestamps.
Use `crop` with x, y, width and height in canvas pixels before scaling. The default `max_width` is 960. The maximum is 4096.
Set `include_images: true` to receive PNG content blocks in sample order, up to 6 MiB per batch.
The default response contains metadata only. Verify fonts, rotated video and complex animation separately.

For a new sign, start with approved text in one timed ASS event. Call `analyze_typesetting` with a confirmed target in PlayRes units. For temporal analysis, opt in with `temporal: true` and `video_path`, then select one sign with `region_id` or let the analyzer detect it. Temporal mode supports `inspect` and `create`, including `track_motion` when needed. Do not combine it with masks, batches, groups, or complementary placement. It shares the sibling `.keyframes` cache with `analyze_timing` and builds that cache on a miss.

```json
{
  "ass_path": "episode.ass",
  "expected_revision": "<current revision>",
  "event_id": 12,
  "mode": "create",
  "target": {"x": 600, "y": 200, "width": 720, "height": 120},
  "min_font_size": 32,
  "max_font_size": 100
}
```

The default `inspect` mode measures visible pixels at the midpoint. `create` centers a plain single line and searches for a fitting font size.
`create` and `adapt` measure uppercase visible lettering. `inspect` measures the original text. Keep ASS tags and escapes intact.
For new signs only, set `min_scale_x` from 90 to 100 to allow horizontal compression at the minimum font size.
Only use `adapt` for an explicit resize of a simple positioned sign. It preserves placement and can reduce font size.
During translation, retain existing master compositions. Never run fitting automatically.

### Select a family by visual similarity

For a new sign, supply `video_path` and `mode: "create"` to `analyze_typesetting`.
Pass a short list of approved family names, for example `"font_candidates": ["Lato", "Tinos", "Teko"]`.
The [project list](templates/skills/subtitle-technical/references/fonts.md#approved-sign-families) guides the caller.
The server treats the supplied list as the complete selection. It does not read project instructions.

- Supply 1 to 8 distinct families. Use family names without ASS tags or filenames.
- Use installed faces or supply `fonts_dir`. The server checks the uppercase text against available glyphs.
- Pass each family once. The server compares upright faces with full glyph coverage and checks the PostScript name in the libass log.
- Read `font_family` for the approved family. Read `font_variant` for `family`, `weight`, `ass_name`, `bold`, and `postscript_name`.
- Keep the proposed `\fn` and `\b` together. A named Medium face can use `\b0`. Each group shares one variant.
- For example, `"font_candidates": ["Shippori Mincho B1"]` can produce `{\fnShippori Mincho B1 Medium\b0}` for weight 500.
- The server skips unverified or substituted faces. It does not generate arbitrary instances of variable fonts.
- If no candidate covers the text, the request fails. Omit the list to preserve the style family.
- Verify the result with the same fonts. Visual similarity estimates the appearance. It cannot identify a source font.

### Check local fonts and collisions

Use the same `fonts_dir` for `analyze_typesetting` and ASS previews in `render_frames`.
Supply a trusted folder with up to 256 regular TTF, OTF, TTC, or OTC files totaling at most 128 MiB.
The renderer stages these files temporarily. It skips subfolders. It does not install fonts or change system font discovery.
Check the composite for font substitutions. An available folder does not guarantee a matching face.

Only signs reserve space for other signs. The default styles are `SIGN`, `SIGNS`, `TS`, and `Typesetting` (case-insensitive).
For other sign styles, supply their exact names in `sign_styles`. Never include dialogue or song styles.
Ignore overlap with dialogue. Do not report it or adjust either event.

- Set `collision_padding` in PlayRes units for the minimum gap between rendered bounds. The default is zero.
- Use `allow_overlap_ids` only for confirmed intentional layers, such as the sign's own mask. Refresh IDs after structural edits.
- Use `inspect` with a target to identify conflicts in `overlaps`. The check uses isolated bounding boxes, including outlines and shadows.
- For a static sign, `create` can shift the anchor inside the target. `adapt` preserves the anchor. Both can reduce the size.
- If no size fits, check the target and timing. Never move dialogue, hide other signs, or ignore unrelated IDs to force a fit.
- Check masks separately. Batch mask analysis does not check text placement.
- Render the full composition at entry, midpoint, exit, and near other event boundaries. Check automatic stacking and motion between samples.

The analyzer checks each shared sign interval at its midpoint. Animated events also use samples near both ends.
If the request exceeds 96 collision samples, the analyzer stops without a proposal.

### Detect sign regions locally

For a new sign without a known rectangle, supply `video_path` instead of `target`. Use the matching cut.
The tool decodes one frame without subtitles. It groups contrasting strokes into candidate rows and columns. It filters grid-like patterns. No image goes to a model.
The default sample is the event midpoint. Set `sample_ms` inside the event to choose another frame.
The video seek time equals `sample_ms` plus `offset_ms`.

```json
{
  "ass_path": "episode.ass",
  "expected_revision": "<current revision>",
  "event_id": 12,
  "video_path": "episode.mkv",
  "mode": "create"
}
```

Review `detection.candidates` and `selected_id`. Each candidate gives a PlayRes rectangle, clockwise angle, foreground and background RGB values, contrast ratio and heuristic score.
The score is not a probability. The detector reports up to 32 candidates. It selects a single candidate only if its score reaches 0.80 and contrast reaches 2.
If the selection is ambiguous, use a 1-based `region_id` with the same video and sample. If detection fails, supply a manual rectangle.
In `create` mode, the proposal uses the estimated foreground color and tilt. Inspect the result before applying it.
For `adapt`, supply a confirmed manual rectangle. Retain master compositions during translation.

Read `detection.rows` from top to bottom. Each row lists candidate IDs from left to right. Confirm the reading order against the image.
For one sign, use `region_id`. For several static masks in the same interval, set `mode: "inspect"`, `generate_mask: true`, and `region_ids: [2, 5, 7]`.
Use distinct IDs from the same video, sample, and offset. Omit `target`, `mask_target`, `region_id`, and `track_motion` for a batch.
Read `masks` by region ID. Check warnings for omitted regions. The batch shares video samples and does not assign translated text.
Keep unrelated units, heights, and artwork visible.

### Keep the original lettering visible

For a static sign, use `mode: "create"`, `video_path`, and `complementary: true`.
Use one confirmed `region_id` or supply the original rectangle in `target`.
For example, add these fields to a request with the ASS path, revision, and event ID.

```json
{
  "mode": "create",
  "video_path": "episode.mkv",
  "complementary": true,
  "target": {"x": 240, "y": 320, "width": 450, "height": 96}
}
```

For a batch, use `region_id` or `mask_target` for each source. Omit the item `target`.
Do not combine complementary placement with masks or motion tracking.
Compare `source_target` with the proposed `target` and rendered `bounds`. Check each entry in `batch_results` for a batch.
The server prefers text directly above each original sign when nearby space is clear.
It preserves detected source ink and measurable shadow when the estimates are reliable and legible, and adds a thin contrasting outline only when needed.
If no nearby area fits, it tries a simple centered title area at the top of the frame.
This fallback can cross baked artwork but still avoids existing ASS signs.
For a batch, check `appearance.outline_rgb` and the proposed ASS tags. Set `match_typography: false` to keep the style.
The server proposes text only. Preview the composite before applying it.
See the [placement workflow](templates/skills/subtitle-typesetting/references/files.md#place-text-near-the-original).

### Match typography across scenes

Use `reference_id` for a single complementary sign or set it per item in a static batch.
Use a nonoverlapping sign from the same ASS revision. The reference identifies a layout role, not a text match.
For example, use these fields with the current video, file, revision, and approved font candidates.

```json
{
  "mode": "create",
  "complementary": true,
  "event_id": 21,
  "batch": [
    {"event_id": 21, "reference_id": 4, "region_id": 1, "group": "labels"},
    {"event_id": 22, "reference_id": 5, "region_id": 2, "group": "labels"}
  ]
}
```

The server checks the face against the allowed families and new glyphs. It tries the reference size before reducing it.
Complementary placement checks the previous anchor against current artwork and other signs. Masks use the current geometry.
Review warnings and preview the new contrast. See the [reference requirements](templates/skills/subtitle-typesetting/references/files.md#match-a-recurring-sign).

### Plan static signs in one call

For simultaneous static signs with masks, call `analyze_typesetting` once with `mode: "create"`, `video_path`, `generate_mask: true`, and `batch`.
Use the current revision and the same sample, video offset, and fonts as the preview.
Supply 1 to 16 distinct sign events. Each event must contain one plain line of approved text.
All batch events must overlap in time, with start and end boundaries within 100 ms.
The server uses the actual shared interval and samples collisions over each event's own interval.
Set the top-level `event_id` to the first item. For each item, supply these fields.

- Use `event_id` for the ASS event. Use one confirmed `region_id` or a source rectangle in `mask_target`.
- Omit `target` to expand the lettering into clear space at the sampled times. The source mask stays separate.
- To limit placement, supply an explicit `target` in PlayRes units. Check the returned rectangle against nearby artwork.
- Check `appearance` for the estimated ink color, bold setting, and blur. Without `font_candidates`, the server keeps the style's font family.
- To preserve the style's color, weight, and blur, set `match_typography: false` on that item.
- To share a font size, give up to eight labels the same `group` name. Omit the name for independent titles.

The server checks horizontal space at the anchor and near both ends. It can align labels that share a row.
For three or more labels with similar ink colors, it uses a common color, weight, and blur.
If the estimate is unreliable, the server keeps the style and returns a warning.
The default minimum batch font size is the larger of 8 and the script height divided by 72, rounded down.
Set `min_font_size` for a different minimum. Check legibility at playback size.
The server fits groups in order of first appearance. It checks other signs, masks, and earlier placements.
Keep rectangle and region fields inside each item. Omit `group_targets`, `region_ids`, and motion tracking.
If any mask or placement fails, check the reported events. The server returns no partial plan.
Read `batch_results` by ASS event ID. Check each `mask.target`, lettering `target`, and rendered `bounds`.
Analysis leaves the file intact. After approval, apply `proposal.raw_text` with `update_ass_events`.
Apply the base drawing and all overlays below the text. Refresh the revision after each edit.
Ignore overlaps with dialogue. For moving signs, analyze each sign separately.

For example, fit two labels and an independent title in one call.

```json
{
  "ass_path": "episode.ass",
  "video_path": "episode.mkv",
  "expected_revision": "<current revision>",
  "event_id": 12,
  "mode": "create",
  "generate_mask": true,
  "min_scale_x": 90,
  "batch": [
    {"event_id": 12, "region_id": 3, "group": "labels"},
    {"event_id": 13, "region_id": 8, "group": "labels"},
    {"event_id": 14, "mask_target": {"x": 100, "y": 700, "width": 400, "height": 60},
     "target": {"x": 80, "y": 700, "width": 440, "height": 60}}
  ]
}
```

### Fit a group of labels

Use one group for labels with the same visual role. Fit titles and captions separately.
In `create` mode, supply `group_targets` instead of `target`. Put the primary `event_id` first.
Use 2 to 8 distinct sign events with identical start and end times. Use one plain line per event.
Give each event its own rectangle in PlayRes units. Omit motion and masks.
For a shared family, supply `font_candidates` and `video_path` together. Otherwise, omit both.
For example, use `group_targets: [{"event_id": 4, "target": {"x": 100, "y": 400, "width": 180, "height": 36}}, {"event_id": 5, "target": {"x": 300, "y": 400, "width": 180, "height": 36}}]` with `event_id: 4`.
Use ASS event IDs here. Detection IDs identify image regions only.

The server selects one font size for the group. Set `min_scale_x` to allow limited horizontal compression for individual labels.
Check all entries in `group_proposals` by event ID. If the group does not fit, review spacing and bounds.
Apply the approved proposals together with `update_ass_events`. Check the full composition.

Use this detector for static, high-contrast, near-horizontal lettering. Patterns can look like letters.
Vertical text, perspective, fragmented glyphs, and textured backgrounds can cause errors.
The tool does not recognize words or erase original lettering.

### Track a moving sign

### Cover source lettering

Check `mask.kind` for `flat`, `gradient`, `texture`, or `gradient_texture`.
Static masks can follow the strokes to preserve exposed background. Color bands approximate a linear gradient.
Fine grain is an approximation. The server cannot restore hidden artwork or follow animated textures.
If the mask leaves visible seams or covers details, use complementary placement or adjust the composition manually.

Use `generate_mask: true` with `video_path` in `inspect` or `create`. Confirm the selected region before you use the drawing.
For a static sign, you can supply `target` with the video. Set `mask_target` to the source rectangle if the translation needs more space.
Use PlayRes units for both rectangles. Leave a small clear margin around the source ink.

The server checks the background and ink at the selected time and near both ends.
For a static mask, check the returned `target` against the source. Refinement can exclude a nearby rule or a separate block of text.
If the result excludes required text, select a more precise rectangle. Preserve nearby graphics and identifiers.
With `track_motion`, the server checks seven samples in one shot. Its translation tracker compares visible image patches. Brief occlusions can leave gaps in the confirmed samples.
Read `motion.supported` before using `motion.tags`. The report needs at least five confirmed samples and permits at most one missed sample per gap or interval edge.
If the evidence does not support the full interval, the report retains the confirmed samples. The server withholds motion tags, lettering, and masks.
Review cuts, rotation, and zoom in the composite. The server checks possible cuts between neighboring samples.
If a check fails, read the warnings. A text fit does not guarantee a mask.
A mask can hide nearby artwork. Check all three views with `render_frames`.

1. Use `mask.raw_text` as `text` in a separate `create_ass_events` event. Match the sign interval.
2. If `mask.overlays` is present, append each string as a separate drawing in array order. Use the same interval.
   Put the base below the overlays and the translated text above them. Use a neutral style without effects.
   Preview the masks alone before checking the complete composite.
3. Check the composite at entry, midpoint, and exit. Check adjacent shots and other signs.
4. To change a supported drawing, replace the complete `raw_text` with `update_ass_events`. Never send drawing coordinates to a translation tool.

Use one override block with `\p1` through `\p9`, a space-separated path that starts with `m`, and a final `{\p0}`.
Use `l` for lines, `b` for cubic curves, and `s`, `p`, and `c` for splines. Keep mixed text and drawing events intact.

### Track a new sign

For a new sign in one shot, set `track_motion: true` with `video_path`. Use an event from 250 ms to 15 seconds.
Start with `inspect` to identify the region. Use `create` only for plain approved text. Omit `min_scale_x` and `target`.
Keep the same video, offset, sample and selected region when you request a proposal.

```json
{
  "ass_path": "episode.ass",
  "expected_revision": "<current revision>",
  "event_id": 12,
  "video_path": "episode.mkv",
  "mode": "create",
  "track_motion": true,
  "temporal": true
}
```

Read the optional `temporal` object. Frame indices start at zero. The first hidden frame is `end_frame_exclusive`.
Check `single_shot`, `cache_hit`, and the matched frame count. The analyzer checks consecutive frames and up to four extra frames at either edge.
It preserves brief occlusions at a cut. A region that leaves the screen can lose its match before the last letter disappears.
Review the entry and exit before you use `temporal.patch` with `apply_timing`. The preview uses the proposed interval.
Apply only the selected ID against the current revision. Reanalyze after timing changes.
Temporal analysis leaves the ASS intact. It skips timing proposals for uncertain or cross-cut intervals.

The tracker checks seven times in both directions from the reference frame. It compares detected regions and visible image patches.
It estimates linear displacement, rotation and uniform zoom. Stationary signs use `\pos`. Moving signs use `\move`.
A change in tilt or scale uses one `\t` with event-relative times.
The `motion` report lists sample times and rectangles. `max_error_px` gives the largest per-axis position residual in script pixels.
For unmasked linear motion without rotation or zoom, the server looks for a stable band above the source lettering, then below it.
It keeps the same velocity. Check `source_target` against `target` and use the complete `proposal.raw_text`.
The original `motion.tags` describe the tracked source. The proposed position can differ.
The server samples each destination and keeps one ink color across the shot. It preserves readable source ink.
If contrast falls below 4.5 to 1 over more than one fifth of a sample, it tests light and dark alternatives.
It adds an outline if neither alternative passes every sample. This check estimates contrast from the video before rendering the text.
A proposal must fit at all confirmed samples. The ordinary `bounds` field describes the reference sample. Preview gaps and interval edges before applying the proposal.
If motion is supported but text does not fit near the source for the full track, the server tries a fixed top-center proposal. It checks the top area against every confirmed video sample and active sign collisions. The proposal uses uppercase text and an ink with sampled contrast. It does not use a moving mask, so the source lettering remains visible. Check the complete shot before applying it.
Tracking stops for suspected cuts, lost or ambiguous matches, or inconsistent trajectories. Check the source before changing the interval.
No operation splits events or writes the proposal. Apply approved changes with `update_ass_events`.
Sampling can miss brief changes between frames. Review the saved composite at playback speed, especially for variable frame rates.
Bounds and fit describe the proposal when present. Overlap checks sample isolated masks at the midpoint of each shared interval, up to 12 other events.
Check warnings and the full composite before delivery. Only apply approved `id` and `raw_text` through `update_ass_events`. Render the new revision again.

Syntax references: [libass ASS format guide](https://github.com/libass/libass/wiki/ASS-File-Format-Guide) and [Aegisub override tag manual](https://aegisub.org/docs/latest/ass_tags/).

## Windows releases

Push a stable version tag such as `v0.12.0` to build and publish a Windows release. The tag must match the stable `version` in `Cargo.toml`.

The workflow runs formatting checks, Clippy, and the test suite on `windows-latest`. It then builds the locked release for `x86_64-pc-windows-msvc` and publishes these two files:

- `aegisub-mcp.exe`
- `aegisub-mcp.exe.sha256`

The checksum file uses the `sha256sum` format: a lowercase SHA-256 hash, two spaces, the executable filename, and a final LF newline. The workflow uses the repository's `GITHUB_TOKEN` with write access only in the publish job. A rerun succeeds when the published release already contains both required files. It fails when the existing release is a draft or is missing either file.

The public `IncYami/scoop-bucket` repository runs an independent workflow every hour and supports manual runs. It reads the latest public release without a personal access token and updates the Scoop manifest. Install the bucket and package with:

```powershell
scoop bucket add incyami https://github.com/IncYami/scoop-bucket
scoop install aegisub-mcp
```

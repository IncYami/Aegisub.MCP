# Aegisub.MCP

Aegisub.MCP is a Rust server for direct subtitle editing. ASS is the primary format. The server also supports simple SRT and WebVTT cues. Do not require persistent intermediate JSON files.

## Environment

- Enter the development environment with `nix-shell` before building or testing.
- After Rust changes, run `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.
- Keep ASS parsing and editing separate from the MCP interface.
- Use Brazilian Portuguese when you chat with the user.

## Git and versioning

- Commit completed project changes. Push the updated `main` branch to `origin`. Do not leave completed work only in the local working tree.
- For each commit that changes Rust application code, increase the package version in `Cargo.toml`. Update `Cargo.lock` in the same commit.
- Increase the patch version for fixes or internal changes. During `0.x` development, increase the minor version for new features or incompatible API changes. After `1.0.0`, increase the major version for incompatible changes.
- Changes limited to documentation, instructions, or Nix packaging do not require an application version increase.

## Writing conventions

Use American English for technical documentation, code comments, project messages, MCP tool descriptions, skill instructions, and skill interface metadata.

Apply selected principles from ASD-STE100 Issue 9 to technical English.

- Use the imperative for instructions. Prefer active voice and simple verb forms.
- Put a condition before the action it controls. Give one action per step when practical.
- Name the object of each action. Use one term for each concept.
- Keep each paragraph on one topic. Remove redundant words, idioms, and contractions.
- Aim for 20 words or fewer per instruction and 25 or fewer per descriptive sentence. Keep necessary detail even when it requires more words.
- Preserve technical accuracy, code syntax, identifiers, tool names, and parameter names.
- Treat these rules as writing guidance. Do not require the full STE dictionary or claim formal compliance.

Write each target-language editorial profile in its own language. Preserve the original languages of examples, source material, and subtitles. Apply the requested editorial profile to creative text.

## Skill development

- Store reusable skills under `templates/skills/<skill-name>/`. Store editorial profiles under `templates/languages/<language-tag>.md`.
- Keep each skill independent of individual shows, target languages, and prior workflow stages. State the inputs the task actually requires.
- Keep `SKILL.md` concise. Describe when to use the skill in its front matter.
- Put detailed procedures in `references/`. Link them with relative paths. Load only the references that apply to the task.
- Keep common file operations in `templates/references/mcp.md` and track comparison in `templates/references/context.md`.
- Link both guides from the installed skills and the project template. Read each guide only when its procedure applies.
- Keep the Project Knowledge guide in `templates/references/knowledge.md`. Link it from each skill.
- Keep the OKF 0.3 index and three concept templates in `templates/knowledge/`. Use the canonical language tag in the directory path and file contents.
- Keep four core skills. Translation checks coverage, Review checks language, Technical checks integrity and timing, and Typesetting checks rendered scenes.
- Install Notes for optional use. Accept an approved list without a Journal. Keep QC inside the relevant skills.
- Keep the optional Journal guide and blank template in `templates/references/`. Never require logs for routine work.
- Keep episode records outside the installation templates. Test previews, repeat installation, and preservation of customized references.
- Keep shared guidance in one place. Put project-specific choices in the consuming project.
- Keep style conventions and font selection in skill references. Expose editing capabilities through MCP tools.
- Document actual tool behavior and limits. Keep proposed APIs separate from operational instructions.
- After structural changes, validate skill metadata and relative links. Test representative tasks, including read-only requests.

## Terminology

Use these terms consistently. Preserve literal ASS field names and API identifiers even when they differ from the terms below.

| Term | Meaning |
|---|---|
| Source language | Language of the material for translation |
| Target language | Language of the resulting translation |
| Source subtitle | Input subtitle that supplies text or context |
| Master subtitle | Technical reference for segmentation, timing, and composition |
| Working subtitle | File that receives edits |
| Event | One ASS event record |
| Dialogue | Speech, thoughts, or narration. An ASS `Dialogue:` record can also contain a song, sign, or drawing. |
| Sign | On-screen text |
| Song | Lyrics, including opening, ending, and insert songs |
| Style | Named ASS formatting definition |
| Override tag | Inline ASS formatting instruction |
| Revision | Identifier for a specific file version |
| Review | Check of meaning or language |
| Audit | Verification of file contents or changes against a policy |
| Timing | Synchronization of subtitle events |
| Typesetting | Visual composition of subtitle events |
| Editorial profile | Writing conventions for a target language |

## Layout

- `build.rs` indexes templates for the executable. Include `templates/` in package builds.
- Keep OKF 0.3 support inside this MCP server. Use `src/okf.rs` for bundle discovery, parsing, search, and validation.
- Keep format checks in `src/okf/checks.rs` and subtitle-specific rules in `src/okf/glossary.rs`.
- Keep `search_okf` and `validate_okf` read-only. Test malformed metadata, reserved files, and scoped terms.
- `src/project.rs` installs skills, shared references, Project Knowledge, and the selected language profile under `.agents/`. It renders `templates/AGENTS.md.in` as the project root `AGENTS.md`. Preserve existing files.
- `src/mcp.rs` defines the tool interface and adapts arguments for the subtitle core.
- `src/subtitle/ass.rs` parses ASS syntax and preserves the original structure.
- `src/subtitle/query.rs` presents events. `edit.rs` validates and writes changes.
- `src/subtitle/automation/` handles typesetting transformations, including static and animated character gradients.
- `src/subtitle/context.rs` aligns external tracks by time.
- `src/subtitle/group.rs` groups exact visible text across styles and times. It applies a translation atomically to eligible group members.
- `src/subtitle/timed_text.rs` parses SRT and WebVTT cues.
- `src/subtitle/autosave.rs` creates a timestamped `.ORIGINAL` copy in the sibling `.autosave` directory. It serializes edits across server processes and saves each displaced version.
- `src/subtitle/ass_creation.rs` creates empty working files with a configurable `Default` style.
- `src/subtitle/event_import.rs` copies events from a source subtitle. `direct_events.rs` creates new ASS events.
- `src/subtitle/ass_lines.rs` reads `Dialogue` fields in the declared order for audits and structural edits.
- `src/subtitle/ass_mutation.rs` updates, deletes, moves, and restores events and versions under revision checks.
- `src/subtitle/audit.rs` compares exact ASS revisions and reports policy violations without writing.
- `src/subtitle/font_collect.rs` checks styles, inline tags, installed faces, variants, and glyph coverage. Use DirectWrite on Windows and Fontconfig on other platforms. It copies original files without overwriting existing files. Do not convert fonts, create subsets, or split collections.
- `src/subtitle/timing.rs` analyzes CFR and VFR timelines and shot boundaries. It can use `ffprobe` and `ffmpeg` and cache results in `.keyframes/`. It applies reviewed timing patches atomically to registered ASS files.

## Subtitle integrity

- Preserve unrelated sections, order, fields, styles, comments, attachments, encoding, BOM, and line endings.
- Read field order from `Format:`. Do not assume fixed positions.
- Separate visible text from ASS tags, escapes, and drawings. Preserve unknown tags.
- If an edit cannot preserve the structure safely, return an explicit error without writing.
- Before you write, validate the entire batch. Read the file again to detect concurrent changes.
- Use temporary copies of `tests/fixtures/sample.ass` in tests. Never overwrite the original fixture.
- Before you register an existing subtitle for editing, require a successful original copy.
- Accept edits only for files registered in the current server session. Never edit a file inside `.autosave`.

## References

For syntax and rendering decisions, consult the [libass ASS format guide](https://github.com/libass/libass/wiki/ASS-File-Format-Guide) and the [Aegisub override tag manual](https://aegisub.org/docs/latest/ass_tags/).

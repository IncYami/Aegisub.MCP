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

- Keep one crate and one executable. Give each top-level module a directory and a `mod.rs` entry point.
- Start the stdio service in `src/main.rs`. Keep tool parameters and response conversion in the matching feature file under `src/mcp/`.
- Keep the shared editing session and tool registration in `src/mcp/server.rs`. Verify the public contract in `src/mcp/tests.rs`.
- Put domain logic in the module that owns the operation. Limit cross-module access to required types and functions.
- Keep unit tests near their implementation. Keep shared fixtures in `tests/fixtures/`.
- When moving a tool, compare its name, description, schema, defaults, response blocks, and error behavior with the previous version.

| Module | Ownership |
| --- | --- |
| `src/project/` | Install the root `AGENTS.md` from `templates/AGENTS.md.in` and project assets under `.agents/`. Preserve existing files. `build.rs` indexes the templates. |
| `src/okf/` | Keep OKF 0.3 discovery, parsing, search, and validation in the server. Keep format checks in `checks.rs` and terminology rules in `glossary.rs`. Keep both tools read-only. Test malformed metadata, reserved files, missing bundles, and scoped terms. |
| `src/subtitle/` | Keep document, event, and error types here. Use `query.rs`, `context.rs`, and `group.rs` for event views, track alignment, and groups. Use `timed_text.rs` for SRT and WebVTT. |
| `src/subtitle/ass/` | Preserve ASS syntax in `parser.rs` and declared field order in `lines.rs`. Use `create.rs`, `events.rs`, `import.rs`, and `mutation.rs` for script and event changes. Keep global properties and styles together. |
| `src/subtitle/automation/` | Rebuild supported static and animated character gradients during text edits. |
| `src/fonts/` | Use DirectWrite on Windows and Fontconfig on other platforms. Check styles, inline tags, variants, and glyph coverage. Copy original font files without overwriting or converting them. Preserve font collections. |
| `src/video/` | Select frames in `frames.rs`. Keep FFmpeg rendering, temporary local fonts, and renderer checks in `render.rs`. |
| `src/timing/` | Keep CFR and VFR analysis in `analysis.rs`, shared frame and shot timelines in `src/video/timeline.rs`, and patch application in `apply.rs`. Preserve the sibling `.keyframes/` cache shared by `analyze_timing` and opt-in temporal typesetting analysis. |
| `src/typesetting/` | Keep fitting and sign collisions with composition. Group detection, masks, and motion in their own subdirectories. Return proposals for review. |

Use `subtitle/edit.rs` for text changes and `subtitle/autosave.rs` for serialized writes across processes. Preserve the timestamped original and each displaced version. Use `subtitle/audit.rs` to compare exact revisions without writing.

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

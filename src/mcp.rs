use crate::{okf, project, subtitle};
use rmcp::{
    ServerHandler, handler::server::wrapper::Parameters, model::CallToolResult, schemars, tool,
    tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
pub(crate) struct SubtitleServer {
    editable_files: Arc<Mutex<HashSet<PathBuf>>>,
}

fn tool_error(message: impl Into<String>) -> CallToolResult {
    CallToolResult::structured_error(serde_json::json!({ "error": message.into() }))
}

impl SubtitleServer {
    fn register_editable_file(&self, path: &str) -> Result<(), String> {
        let path =
            fs::canonicalize(path).map_err(|e| format!("Cannot resolve editable subtitle: {e}"))?;
        if path
            .components()
            .any(|component| component.as_os_str() == ".autosave")
        {
            return Err("Files inside .autosave cannot be edited".to_owned());
        }
        self.editable_files
            .lock()
            .map_err(|_| "Editable file registry is unavailable".to_owned())?
            .insert(path);
        Ok(())
    }

    fn require_editable_file(&self, path: &str) -> Result<(), String> {
        let canonical =
            fs::canonicalize(path).map_err(|e| format!("Cannot resolve editable file: {e}"))?;
        if canonical
            .components()
            .any(|component| component.as_os_str() == ".autosave")
        {
            return Err("Files inside .autosave cannot be edited".to_owned());
        }
        let registered = self
            .editable_files
            .lock()
            .map_err(|_| "Editable file registry is unavailable".to_owned())?
            .contains(&canonical);
        if registered {
            Ok(())
        } else {
            Err("Edits require a subtitle prepared by prepare_subtitle or created by create_ass in this server session".to_owned())
        }
    }
}

fn tool_result<T: Serialize>(result: Result<T, subtitle::SubtitleError>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(
            serde_json::to_value(value).expect("serializable tool response"),
        ),
        Err(error) => {
            CallToolResult::structured_error(serde_json::json!({ "error": error.to_string() }))
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ListArgs {
    path: String,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    query_regex: bool,
    #[serde(default)]
    contexts: Vec<ContextArgs>,
    #[serde(default)]
    proximity_ms: Option<u32>,
    #[serde(default)]
    start_ms: Option<u64>,
    #[serde(default)]
    end_ms: Option<u64>,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    layer: Option<String>,
    #[serde(default)]
    include_raw: bool,
    /// Include the ASS layer, actor name, margins, and effect when available.
    #[serde(default)]
    include_metadata: bool,
    #[serde(default)]
    diagnose_context: bool,
    #[serde(default)]
    changed_since_path: Option<String>,
    #[serde(default)]
    changed_since_revision: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ListGroupsArgs {
    path: String,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    query_regex: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct GetArgs {
    path: String,
    id: usize,
    #[serde(default)]
    include_raw: bool,
    /// Include the ASS layer, actor name, margins, and effect when available.
    #[serde(default)]
    include_metadata: bool,
    #[serde(default)]
    contexts: Vec<ContextArgs>,
    #[serde(default)]
    proximity_ms: Option<u32>,
    #[serde(default)]
    diagnose_context: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ContextArgs {
    name: String,
    path: String,
    /// Restrict this track to selected styles. An empty list accepts all styles.
    #[serde(default)]
    styles: Vec<String>,
    /// Select text or drawing. The default excludes drawings.
    #[serde(default)]
    kind: Option<String>,
    /// Shift source times for matching only. Positive values move the source later.
    #[serde(default)]
    offset_ms: i64,
}

fn context_tracks(args: Vec<ContextArgs>) -> Vec<subtitle::ContextTrack> {
    args.into_iter()
        .map(|context| subtitle::ContextTrack {
            name: context.name,
            path: context.path,
            styles: context.styles,
            kind: context.kind,
            offset_ms: context.offset_ms,
        })
        .collect()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReplaceArgs {
    path: String,
    id: usize,
    expected_revision: String,
    visible_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReplaceGroupArgs {
    path: String,
    group_id: usize,
    expected_revision: String,
    source_text: String,
    translated_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct InitializeProjectArgs {
    /// Absolute path to the project directory. Omit the .agents suffix.
    project_path: PathBuf,
    /// Target editorial profile. Defaults to pt-BR.
    #[serde(default = "default_language")]
    target_language: String,
    /// List missing files without creating any files or directories.
    #[serde(default)]
    dry_run: bool,
}

fn default_language() -> String {
    "pt-BR".into()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct InspectAssArgs {
    path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateAssArgs {
    path: String,
    expected_revision: String,
    /// Set Script Info keys to ASS strings. Use null to remove an optional key.
    #[serde(default)]
    script_info: std::collections::BTreeMap<String, Option<String>>,
    /// Apply actions in order. Use ASS column names and string values in fields.
    #[serde(default)]
    styles: Vec<subtitle::StyleChange>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct PrepareSubtitleArgs {
    source_path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct CreateAssArgs {
    destination_path: String,
    #[serde(default = "default_title")]
    title: String,
    #[serde(default = "default_play_res_x")]
    play_res_x: u32,
    #[serde(default = "default_play_res_y")]
    play_res_y: u32,
    #[serde(default = "default_font_name")]
    font_name: String,
    #[serde(default)]
    font_size: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct InsertEventsArgs {
    destination_path: String,
    expected_revision: String,
    source_path: String,
    source_ids: Vec<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct CreateAssEventArgs {
    start: String,
    end: String,
    text: String,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    layer: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    margin_l: Option<String>,
    #[serde(default)]
    margin_r: Option<String>,
    #[serde(default)]
    margin_v: Option<String>,
    #[serde(default)]
    effect: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct CreateAssEventsArgs {
    destination_path: String,
    expected_revision: String,
    events: Vec<CreateAssEventArgs>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AssEventPatchArgs {
    id: usize,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    end: Option<String>,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    layer: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    margin_l: Option<String>,
    #[serde(default)]
    margin_r: Option<String>,
    #[serde(default)]
    margin_v: Option<String>,
    #[serde(default)]
    effect: Option<String>,
    #[serde(default)]
    raw_text: Option<String>,
    #[serde(default)]
    allow_escape_changes: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UpdateAssEventsArgs {
    path: String,
    expected_revision: String,
    patches: Vec<AssEventPatchArgs>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DeleteAssEventsArgs {
    path: String,
    expected_revision: String,
    ids: Vec<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct MoveAssEventArgs {
    path: String,
    expected_revision: String,
    id: usize,
    #[serde(default)]
    before_id: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RestoreAssVersionArgs {
    path: String,
    expected_revision: String,
    version_path: String,
}

fn default_audit_fields() -> Vec<String> {
    vec!["Text".to_owned()]
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AuditPolicyArgs {
    #[serde(default = "default_audit_fields")]
    allowed_fields: Vec<String>,
    #[serde(default)]
    allowed_event_ids: Vec<usize>,
    #[serde(default)]
    allow_non_dialogue_changes: bool,
    #[serde(default)]
    allow_event_count_changes: bool,
    #[serde(default)]
    allow_reordering: bool,
    #[serde(default)]
    allow_gradient_rebuild: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AuditArgs {
    baseline_path: String,
    edited_path: String,
    expected_baseline_revision: String,
    expected_edited_revision: String,
    #[serde(default)]
    policy: Option<AuditPolicyArgs>,
    #[serde(default)]
    include_unchanged_ids: bool,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct CollectFontsArgs {
    ass_path: String,
    /// Inspect font coverage and plan copies without creating directories or files.
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    destination_path: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AnalyzeTimingArgs {
    path: String,
    #[serde(default)]
    fps: Option<String>,
    #[serde(default)]
    frame_times_ms: Vec<f64>,
    #[serde(default)]
    timecodes_path: Option<String>,
    #[serde(default)]
    video_path: Option<String>,
    #[serde(default = "default_scene_threshold")]
    scene_threshold: f64,
    #[serde(default)]
    shot_boundary_frames: Vec<usize>,
    #[serde(default)]
    shot_boundary_ms: Vec<f64>,
    #[serde(default)]
    keyframes_path: Option<String>,
    #[serde(default)]
    video_offset_ms: i64,
    #[serde(default = "default_window_frames")]
    start_window_frames: usize,
    #[serde(default = "default_window_frames")]
    end_window_frames: usize,
    #[serde(default = "default_max_gap_frames")]
    max_gap_frames: usize,
    #[serde(default)]
    target_gap_frames: usize,
    #[serde(default = "default_min_duration_ms")]
    min_duration_ms: u64,
    #[serde(default)]
    style_filter: Option<Vec<String>>,
    #[serde(default)]
    include_all_styles: bool,
}

fn default_window_frames() -> usize {
    4
}

fn default_max_gap_frames() -> usize {
    3
}

fn default_min_duration_ms() -> u64 {
    400
}

fn default_scene_threshold() -> f64 {
    0.35
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct TimingPatchArgs {
    id: usize,
    start: String,
    end: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ApplyTimingArgs {
    path: String,
    expected_revision: String,
    patches: Vec<TimingPatchArgs>,
}

fn default_title() -> String {
    "Untitled".to_owned()
}

fn default_play_res_x() -> u32 {
    1920
}
fn default_play_res_y() -> u32 {
    1080
}
fn default_font_name() -> String {
    "Lato".to_owned()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SegmentArgs {
    path: String,
    id: usize,
    expected_revision: String,
    old_text: String,
    new_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct BatchEditArgs {
    id: usize,
    visible_text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct BatchArgs {
    path: String,
    expected_revision: String,
    edits: Vec<BatchEditArgs>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct OkfArgs {
    /// Absolute path to a single OKF bundle, normally .agents/knowledge/<language-tag>.
    bundle_path: PathBuf,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SearchOkfArgs {
    /// Absolute path to a single OKF bundle, normally .agents/knowledge/<language-tag>.
    bundle_path: PathBuf,
    /// Literal text to find in concept metadata or body lines.
    query: String,
    #[serde(default)]
    offset: usize,
    /// Maximum number of matches, from 1 to 100. Defaults to 20.
    limit: Option<usize>,
}

#[tool_router]
impl SubtitleServer {
    #[tool(
        description = "Search one local OKF 0.3 bundle without writing files. Match literal text case-insensitively. Check status, scope, and source form before using a result. Use offset and limit for pagination."
    )]
    fn search_okf(&self, Parameters(args): Parameters<SearchOkfArgs>) -> CallToolResult {
        okf::search(
            &args.bundle_path,
            &args.query,
            args.offset,
            args.limit.unwrap_or(20),
        )
        .map(CallToolResult::structured)
        .unwrap_or_else(tool_error)
    }

    #[tool(
        description = "Check one local OKF 0.3 bundle and its subtitle glossary without writing files. Return valid, concept_count, errors, and warnings. Inspect findings before using or promoting terms."
    )]
    fn validate_okf(&self, Parameters(args): Parameters<OkfArgs>) -> CallToolResult {
        okf::validate(&args.bundle_path)
            .map(CallToolResult::structured)
            .unwrap_or_else(tool_error)
    }

    #[tool(
        description = "Initialize a subtitle project at an absolute project_path. Install AGENTS.md, four core skills with built-in quality checks, optional Notes, shared guides, a target_language profile (default pt-BR), and OKF 0.3 templates. Preserve existing files. Never create an episode Journal. Set dry_run to true for a preview. Report the root file status in agents_md and relative .agents paths in created, would_create, unchanged, and preserved."
    )]
    fn initialize_project(
        &self,
        Parameters(args): Parameters<InitializeProjectArgs>,
    ) -> CallToolResult {
        match project::initialize(&args.project_path, &args.target_language, args.dry_run) {
            Ok(result) => tool_result(Ok(result)),
            Err(message) => tool_error(message),
        }
    }

    #[tool(
        description = "Inspect ASS fonts. Set dry_run to true for a read-only preview. By default, copy matching installed files without changing their contents. Reads style fonts and inline font overrides, checks used glyphs with DirectWrite on Windows or Fontconfig on other platforms, and warns when a font or requested bold/italic face is missing. Copies original TTF, OTF, TTC, or OTC files once each with organized filenames; variable fonts and collections remain intact. Defaults to a fonts directory beside ass_path; destination_path may select another directory. Never edits the subtitle or overwrites existing font files. Returns copied files and structured warnings."
    )]
    fn collect_fonts(&self, Parameters(args): Parameters<CollectFontsArgs>) -> CallToolResult {
        tool_result(subtitle::collect_fonts(
            &args.ass_path,
            args.destination_path.as_deref(),
            args.dry_run,
        ))
    }

    #[tool(
        description = "Save a timestamped .ORIGINAL copy of an existing ASS, SSA, SRT or WebVTT subtitle in a sibling .autosave directory, then authorize edits to the original file in this server session. Edits save the displaced version in .autosave with an .AUTOSAVE suffix. Original copies and displaced versions are never edited by MCP tools. Returns editable_path, backup_path and the current revision."
    )]
    fn prepare_subtitle(
        &self,
        Parameters(args): Parameters<PrepareSubtitleArgs>,
    ) -> CallToolResult {
        match subtitle::prepare_subtitle(&args.source_path) {
            Ok(prepared) => {
                if let Err(message) = self.register_editable_file(&prepared.editable_path) {
                    return tool_error(message);
                }
                tool_result(Ok(prepared))
            }
            Err(error) => tool_result::<subtitle::PreparedSubtitleResult>(Err(error)),
        }
    }

    #[tool(
        description = "Render original video, transparent ASS subtitles, or a composite with FFmpeg. Supply expected_revision with ass_path. Use fonts_dir for trusted local ASS fonts. Request include_images only for visual checks. This tool leaves inputs intact."
    )]
    fn render_frames(&self, Parameters(args): Parameters<subtitle::FrameArgs>) -> CallToolResult {
        use base64::Engine;
        match subtitle::render_frames(args) {
            Ok(frames) => {
                let mut output = CallToolResult::structured(
                    serde_json::to_value(&frames).expect("serializable frames"),
                );
                for png in frames.images {
                    output.content.push(rmcp::model::ContentBlock::image(
                        base64::engine::general_purpose::STANDARD.encode(png),
                        "image/png",
                    ));
                }
                output
            }
            Err(e) => tool_error(e.to_string()),
        }
    }

    #[tool(
        description = "Measure an ASS sign. To keep original lettering visible, use create with video_path and complementary=true. Identify the original with region_id or target. Prefer centered placement below the original. Check adaptive outlines over artwork and alternate positions above or in decorative bands. For recurring signs, use reference_id on a single complementary sign or each batch item. Supply a static sign ID from another scene in the same ASS and approve explicit faces with font_candidates. Check warnings for size or position changes. For 1 to 16 simultaneous static signs, use batch with video_path and either complementary or generate_mask. Map each event to region_id or mask_target. Omit item target for complementary placement or automatic expansion around masks. Use group for a shared size. Check appearance or set match_typography false to skip color, bold and blur estimates. Put event_id first. Read batch_results by event ID. In create mode, use group_targets for 2 to 8 labels with one font size. Put event_id first. Check group_proposals by ASS event ID. Optionally pass 1 to 8 approved font_candidates in create mode with video_path to choose a visually similar local or installed font variant. One variant is selected per group. Results report the approved base family in font_family and the verified face in font_variant. Use the same fonts_dir as render_frames. Check collisions only between signs. Use sign_styles for additional sign styles and collision_padding for spacing. Keep dialogue in previews. Exclude only intentional layers with allow_overlap_ids. Supply target in PlayRes units or video_path to detect text regions, colors and tilt locally. Check detection.rows for candidate IDs in spatial order. Select one region_id for fitting or pass region_ids with inspect and generate_mask for static masks. Create and adapt fit uppercase visible lettering. Set generate_mask with video_path for flat backgrounds, static gradients and fine textures. Draw mask.raw_text first, then each mask.overlays entry in order, then the lettering. Verify refined static mask bounds near rules and adjacent text. Set track_motion for linear movement, rotation and zoom across video samples. Use create for plain approved text. Only use adapt for explicit resizing of a simple positioned sign. Returns proposals without edits or images. Preserve master typesetting during translation."
    )]
    fn analyze_typesetting(
        &self,
        Parameters(args): Parameters<subtitle::TypesettingArgs>,
    ) -> CallToolResult {
        tool_result(subtitle::analyze_typesetting(args))
    }

    #[tool(
        description = "Read Script Info, V4+ style definitions, style references and the current revision without registration or file changes."
    )]
    fn inspect_ass(&self, Parameters(args): Parameters<InspectAssArgs>) -> CallToolResult {
        tool_result(subtitle::inspect_ass(&args.path))
    }

    #[tool(
        description = "Update Script Info and global styles in one registered ASS file. Use the current revision. Create a style from an existing style, update fields, rename with event and reset references, or delete an unused style. The server saves the previous version. Resolution changes do not scale events or styles."
    )]
    fn update_ass(&self, Parameters(args): Parameters<UpdateAssArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::update_ass(
            &args.path,
            &args.expected_revision,
            &args.script_info,
            &args.styles,
        ))
    }

    #[tool(
        description = "Create a new empty ASS subtitle with a complete base script, one Default style and an Events format. Requires a destination_path ending in .ass; existing files are never overwritten. Optional title, play_res_x, play_res_y, font_name and font_size customize the base. At 1920x1080 the default style uses Lato 80, bold, near-white text, 3.75 outline, 2.25 shadow, and 120/120/60 margins. Style dimensions scale with script resolution. The returned working_path is registered for edits in this server session."
    )]
    fn create_ass(&self, Parameters(args): Parameters<CreateAssArgs>) -> CallToolResult {
        if std::path::Path::new(&args.destination_path)
            .components()
            .any(|component| component.as_os_str() == ".autosave")
        {
            return tool_error("Cannot create an editable subtitle inside .autosave");
        }
        let options = subtitle::AssTemplateOptions {
            title: args.title,
            play_res_x: args.play_res_x,
            play_res_y: args.play_res_y,
            font_name: args.font_name,
            font_size: args.font_size,
        };
        match subtitle::create_ass(&args.destination_path, &options) {
            Ok(created) => {
                if let Err(message) = self.register_editable_file(&created.working_path) {
                    return tool_error(message);
                }
                tool_result(Ok(created))
            }
            Err(error) => tool_result::<subtitle::AssCreationResult>(Err(error)),
        }
    }

    #[tool(
        description = "Insert one or more source cues into an editable ASS subtitle prepared by prepare_subtitle or created by create_ass. Pass source_ids such as [1] or [1,2,3], source_path in ASS, SRT or WebVTT, destination_path, and expected_revision. Copies timing and text into new Default-style Dialogue events in the requested order. The imported source is never edited. Plain SRT/WebVTT cues only; ASS override text is retained. The batch is atomic and returns the new revision and autosave_path for the displaced subtitle."
    )]
    fn insert_events_from_source(
        &self,
        Parameters(args): Parameters<InsertEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.destination_path) {
            return tool_error(message);
        }
        tool_result(subtitle::insert_events_from_source(
            &args.destination_path,
            &args.expected_revision,
            &args.source_path,
            &args.source_ids,
        ))
    }

    #[tool(
        description = "Create one or more Dialogue events directly in an editable ASS subtitle prepared by prepare_subtitle or created by create_ass. Pass destination_path, expected_revision, and an events array with start and end in h:mm:ss.cc format plus raw ASS text. Style defaults to Default; layer, name, margins, and effect are optional. Text may contain commas and valid ASS override tags, including unknown tags, but must remain on one physical line. Use a separate event for a pure vector path with a drawing mode and a final \\p0 block. All events are validated and written atomically using the destination Events Format field order. Returns created events, the new revision, and autosave_path."
    )]
    fn create_ass_events(
        &self,
        Parameters(args): Parameters<CreateAssEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.destination_path) {
            return tool_error(message);
        }
        let events = args
            .events
            .into_iter()
            .map(|event| subtitle::NewAssEvent {
                start: event.start,
                end: event.end,
                text: event.text,
                style: event.style,
                layer: event.layer,
                name: event.name,
                margin_l: event.margin_l,
                margin_r: event.margin_r,
                margin_v: event.margin_v,
                effect: event.effect,
            })
            .collect::<Vec<_>>();
        tool_result(subtitle::create_ass_events(
            &args.destination_path,
            &args.expected_revision,
            &events,
        ))
    }

    #[tool(
        description = "Update fields or raw ASS Text in existing Dialogue events. Only registered .ass files are editable. Pass patches with IDs and selected fields; raw_text replaces the complete Text field, including override tags. Replace a pure drawing only with another supported drawing. ASS escape counts are preserved unless allow_escape_changes is explicitly true. Validates timing, style, fields, override-block structure, and supported positional tags before one atomic write. Requires expected_revision and returns field diffs, new revision, and autosave_path."
    )]
    fn update_ass_events(
        &self,
        Parameters(args): Parameters<UpdateAssEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        let patches = args
            .patches
            .into_iter()
            .map(|patch| subtitle::AssEventPatch {
                id: patch.id,
                start: patch.start,
                end: patch.end,
                style: patch.style,
                layer: patch.layer,
                name: patch.name,
                margin_l: patch.margin_l,
                margin_r: patch.margin_r,
                margin_v: patch.margin_v,
                effect: patch.effect,
                raw_text: patch.raw_text,
                allow_escape_changes: patch.allow_escape_changes,
            })
            .collect::<Vec<_>>();
        tool_result(subtitle::update_ass_events(
            &args.path,
            &args.expected_revision,
            &patches,
        ))
    }

    #[tool(
        description = "Delete selected Dialogue events from a registered .ass file in one atomic write. Requires current expected_revision and one or more unique IDs. Preserves all remaining bytes, creates an autosave, and returns removed IDs. Event IDs after a deletion are reassigned by file order; fetch a new revision and IDs before further edits."
    )]
    fn delete_ass_events(
        &self,
        Parameters(args): Parameters<DeleteAssEventsArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::delete_ass_events(
            &args.path,
            &args.expected_revision,
            &args.ids,
        ))
    }

    #[tool(
        description = "Move one Dialogue event before another Dialogue ID in a registered .ass file; omit before_id to move to the end. Preserves non-Dialogue lines in place and rejects moves across differing Events Format definitions. Requires current expected_revision, creates an autosave, and returns the moved event's new position. IDs change with order; fetch them again afterward."
    )]
    fn move_ass_event(&self, Parameters(args): Parameters<MoveAssEventArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::move_ass_event(
            &args.path,
            &args.expected_revision,
            args.id,
            args.before_id,
        ))
    }

    #[tool(
        description = "Restore a registered .ass subtitle from its own sibling .autosave version. Requires current expected_revision and version_path. The currently active file is preserved as a new autosave before restoring the selected version. This restores the entire file; use update_ass_events to undo only selected event fields."
    )]
    fn restore_ass_version(
        &self,
        Parameters(args): Parameters<RestoreAssVersionArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::restore_ass_version(
            &args.path,
            &args.expected_revision,
            &args.version_path,
        ))
    }

    #[tool(
        description = "Compare two exact ASS revisions without editing either file. Supply baseline_path and edited_path with both expected revision hashes. Reports changed event fields and tags, additions/removals, order and other-section changes, plus violations of an optional policy. Unchanged Text IDs are summarized as unchanged_text_count; pass include_unchanged_ids to also list them. Default policy allows Text edits only. Results are paginated; a report applies only to its returned revisions."
    )]
    fn audit_subtitle(&self, Parameters(args): Parameters<AuditArgs>) -> CallToolResult {
        let policy = args.policy.unwrap_or(AuditPolicyArgs {
            allowed_fields: default_audit_fields(),
            allowed_event_ids: Vec::new(),
            allow_non_dialogue_changes: false,
            allow_event_count_changes: false,
            allow_reordering: false,
            allow_gradient_rebuild: false,
        });
        tool_result(subtitle::audit_subtitle(
            &args.baseline_path,
            &args.edited_path,
            &args.expected_baseline_revision,
            &args.expected_edited_revision,
            &subtitle::AuditPolicy {
                allowed_fields: policy.allowed_fields,
                allowed_event_ids: policy.allowed_event_ids,
                allow_non_dialogue_changes: policy.allow_non_dialogue_changes,
                allow_event_count_changes: policy.allow_event_count_changes,
                allow_reordering: policy.allow_reordering,
                allow_gradient_rebuild: policy.allow_gradient_rebuild,
            },
            args.include_unchanged_ids,
            args.offset,
            args.limit.unwrap_or(50).min(200),
        ))
    }

    #[tool(
        description = "List ASS Dialogue events or SRT/WebVTT cues. Paginate with offset and limit (max 200); filter by visible-text query, overlapping [start_ms,end_ms), style, ASS layer, or kind=text|drawing. The query is a case-insensitive substring; set query_regex to treat it as a case-insensitive regular expression instead. include_raw returns ASS Text fields in a window. changed_since_path and changed_since_revision compare event positions when counts are unchanged; exact reorders are rejected. Use audit_subtitle for structural changes. Set include_metadata for ASS layer, name, margins, and effect. Each context track accepts styles, kind, and offset_ms. Positive offsets move the source later for matching. Context tracks align by time. Set diagnose_context to true. It adds candidates withheld by ambiguous or insufficient matching. Returns current revision."
    )]
    fn list_events(&self, Parameters(args): Parameters<ListArgs>) -> CallToolResult {
        let contexts = context_tracks(args.contexts);
        tool_result(subtitle::list_events_filtered(
            &args.path,
            args.offset,
            args.limit.unwrap_or(50).min(200),
            &contexts,
            args.proximity_ms.unwrap_or(500),
            &subtitle::EventFilters {
                query: args.query,
                query_regex: args.query_regex,
                start_ms: args.start_ms,
                end_ms: args.end_ms,
                style: args.style,
                kind: args.kind,
                layer: args.layer,
                include_raw: args.include_raw,
                include_metadata: args.include_metadata,
                diagnose_context: args.diagnose_context,
                changed_since_path: args.changed_since_path,
                changed_since_revision: args.changed_since_revision,
            },
        ))
    }

    #[tool(
        description = "List subtitle text grouped by exact visible text across the entire ASS, SRT, or WebVTT file. Grouping ignores ASS override tags and does not depend on style, timing, or adjacency. Returns one group per distinct text, including single occurrences, with member IDs, timing, styles, revision, and whether one translation can be applied automatically to every occurrence. The query is a case-insensitive substring; set query_regex to treat it as a case-insensitive regular expression instead. Internal ASS tags that need event-specific placement are flagged. Read-only."
    )]
    fn list_text_groups(&self, Parameters(args): Parameters<ListGroupsArgs>) -> CallToolResult {
        tool_result(subtitle::list_text_groups(
            &args.path,
            args.offset,
            args.limit.unwrap_or(50).min(200),
            args.query.as_deref(),
            args.query_regex,
        ))
    }

    #[tool(
        description = "Get one ASS Dialogue event or SRT/WebVTT cue by its one-based ID. ASS tags are hidden by default; set include_raw to inspect source text. Set include_metadata for ASS layer, name, margins, and effect. Each context track accepts styles, kind, and offset_ms. Positive offsets move the source later for matching. Context tracks align by time. Set diagnose_context to true. It also reports rejected or ambiguous candidates. Returns the file revision required for editing."
    )]
    fn get_event(&self, Parameters(args): Parameters<GetArgs>) -> CallToolResult {
        let contexts = context_tracks(args.contexts);
        tool_result(subtitle::get_event_with_options(
            &args.path,
            args.id,
            args.include_raw,
            args.include_metadata,
            &contexts,
            args.proximity_ms.unwrap_or(500),
            args.diagnose_context,
        ))
    }

    #[tool(
        description = "Replace visible text in an editable subtitle prepared by prepare_subtitle or created by create_ass. Requires the revision from get_event/list_events; fails if the file changed. For ASS, keep every {1}, {2}, etc. tag marker exactly once and in order. Preserves the rest of the file and returns autosave_path for the displaced version."
    )]
    fn replace_text(&self, Parameters(args): Parameters<ReplaceArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::replace_text(
            &args.path,
            args.id,
            &args.expected_revision,
            &args.visible_text,
        ))
    }

    #[tool(
        description = "Apply one translation to every occurrence of an exact visible-text group in a registered editable subtitle. Use group_id, source_text, and expected_revision from list_text_groups. Includes dialogue and signs regardless of style or distance in the file. Validates every event before one atomic write; rejects groups containing read-only events or internal ASS tags whose translated placement is ambiguous. Preserves leading and trailing ASS tags, rebuilds supported per-character gradients, and returns autosave_path."
    )]
    fn replace_text_group(&self, Parameters(args): Parameters<ReplaceGroupArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::replace_text_group(
            &args.path,
            args.group_id,
            &args.expected_revision,
            &args.source_text,
            &args.translated_text,
        ))
    }

    #[tool(
        description = "Replace one unique text segment in an editable subtitle prepared by prepare_subtitle or created by create_ass. Requires the current file revision. The search must occur exactly once; in ASS it cannot cross override tags. Returns autosave_path for the displaced version."
    )]
    fn replace_segment(&self, Parameters(args): Parameters<SegmentArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        tool_result(subtitle::replace_segment(
            &args.path,
            args.id,
            &args.expected_revision,
            &args.old_text,
            &args.new_text,
        ))
    }

    #[tool(
        description = "Atomically replace visible text in multiple events or cues of one editable subtitle prepared by prepare_subtitle or created by create_ass. Every edit must pass validation; duplicate IDs, stale revisions and invalid tag markers reject the entire batch without writing. Returns autosave_path for the displaced version."
    )]
    fn replace_text_batch(&self, Parameters(args): Parameters<BatchArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        let edits = args
            .edits
            .into_iter()
            .map(|edit| subtitle::TextEdit {
                id: edit.id,
                visible_text: edit.visible_text,
            })
            .collect::<Vec<_>>();
        tool_result(subtitle::replace_text_batch(
            &args.path,
            &args.expected_revision,
            &edits,
        ))
    }

    #[tool(
        description = "Analyze ASS, SRT, or WebVTT subtitle timing against frame timestamps and shot boundaries without modifying any file. Proposes frame-accurate start/end snaps to nearby shot boundaries and short-gap closing between consecutive dialogue events. Supply one frame timeline (fps, frame_times_ms, timecodes_path, or video_path) and optional shot boundaries (shot_boundary_frames, shot_boundary_ms, keyframes_path, or video_path scene detection). When video_path is used, detected shot boundaries and timecodes are cached in a sibling .keyframes directory next to the subtitle. Returns proposed changes, frame indices, rules applied, and skipped reasons."
    )]
    fn analyze_timing(&self, Parameters(args): Parameters<AnalyzeTimingArgs>) -> CallToolResult {
        let options = subtitle::TimingAnalysisOptions {
            fps: args.fps,
            frame_times_ms: args.frame_times_ms,
            timecodes_path: args.timecodes_path,
            video_path: args.video_path,
            scene_threshold: args.scene_threshold,
            shot_boundary_frames: args.shot_boundary_frames,
            shot_boundary_ms: args.shot_boundary_ms,
            keyframes_path: args.keyframes_path,
            video_offset_ms: args.video_offset_ms,
            start_window_frames: args.start_window_frames,
            end_window_frames: args.end_window_frames,
            max_gap_frames: args.max_gap_frames,
            target_gap_frames: args.target_gap_frames,
            min_duration_ms: args.min_duration_ms,
            style_filter: args.style_filter,
            include_all_styles: args.include_all_styles,
        };
        tool_result(subtitle::analyze_timing(&args.path, &options))
    }

    #[tool(
        description = "Atomically apply reviewed timing proposals (id, start, end) to a registered editable ASS subtitle prepared by prepare_subtitle or created by create_ass. Requires expected_revision, validates every timing patch before writing, preserves all other fields and tags, and writes an autosave."
    )]
    fn apply_timing(&self, Parameters(args): Parameters<ApplyTimingArgs>) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        let patches = args
            .patches
            .into_iter()
            .map(|p| subtitle::TimingPatch {
                id: p.id,
                start: p.start,
                end: p.end,
            })
            .collect::<Vec<_>>();
        tool_result(subtitle::apply_timing(
            &args.path,
            &args.expected_revision,
            &patches,
        ))
    }
}

#[tool_handler]
impl ServerHandler for SubtitleServer {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(rmcp::model::ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(concat!(
                "To set up a subtitle project, call initialize_project with its directory and target language. ",
                "Use search_okf and validate_okf for the target language's OKF bundle. ",
                "Before you edit an existing subtitle, call prepare_subtitle to back up and register the file. ",
                "Check the current revision before each edit. Each edit saves the previous version. ",
                "Use inspect_ass and update_ass for script properties and global styles. To start a new ASS file, call create_ass. Add events with create_ass_events or insert_events_from_source. ",
                "Preserve styles, layers, timing, and tags unless the user requests changes. ",
                "Check ambiguous timing matches with diagnose_context. ",
                "Use collect_fonts with dry_run true for read-only coverage checks. Copy fonts only when requested. ",
                "Before delivery, compare the ASS file with a known baseline using audit_subtitle."
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn okf_tools_read_initialized_bundle_without_subtitle_registration() {
        let server = SubtitleServer::default();
        let temp = tempfile::tempdir().unwrap();
        project::initialize(temp.path(), "pt-BR", false).unwrap();
        let root = temp.path().join(".agents/knowledge/pt-BR");
        let validate = || {
            server.validate_okf(Parameters(OkfArgs {
                bundle_path: root.clone(),
            }))
        };
        let report = validate().structured_content.unwrap();
        assert_eq!(report["valid"], true, "{report}");
        assert_eq!(report["concept_count"], 3);
        assert_eq!(report["warnings"], serde_json::json!([]), "{report}");
        let path = root.join("glossary.md");
        let content = fs::read_to_string(&path).unwrap() + "\n| ja | 海 | mar | series | | |\n";
        fs::write(&path, &content).unwrap();
        let result = server.search_okf(Parameters(
            serde_json::from_value(serde_json::json!({
                "bundle_path": root, "query": "海"
            }))
            .unwrap(),
        ));
        let found = result.structured_content.unwrap();
        assert_eq!(found["total"], 1, "{found}");
        assert_eq!(found["matches"][0]["path"], "glossary.md");
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
        assert!(server.editable_files.lock().unwrap().is_empty());
        fs::write(&path, content.replace("| pt-BR |", "| es-ES |")).unwrap();
        let mismatch = validate().structured_content.unwrap();
        assert_eq!(mismatch["structure_valid"], true);
        assert_eq!(mismatch["valid"], false);
        fs::write(path, "---\ntype: [\n---\n").unwrap();
        assert_eq!(validate().structured_content.unwrap()["valid"], false);
    }

    #[test]
    fn initialize_project_defaults_to_pt_br_and_reports_errors() {
        let server = SubtitleServer::default();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("New project");
        let request =
            |args| server.initialize_project(Parameters(serde_json::from_value(args).unwrap()));
        let unsupported =
            request(serde_json::json!({"project_path": root, "target_language": "zz-XX"}));
        assert_eq!(unsupported.is_error, Some(true));
        assert!(!root.exists());

        let result = request(serde_json::json!({"project_path": root}));
        let output = result.structured_content.unwrap();
        assert_eq!(output["target_language"], "pt-BR");
        assert_eq!(output["dry_run"], false);
        assert_eq!(output["agents_md"], "created");
        assert!(root.join("AGENTS.md").is_file());
        assert!(root.join(".agents/languages/pt-BR.md").is_file());
        assert!(root.join(".agents/references/journal.md").is_file());
        assert!(root.join(".agents/references/knowledge.md").is_file());
        assert!(root.join(".agents/knowledge/pt-BR/glossary.md").is_file());
        assert!(
            root.join(".agents/references/journal-template.md")
                .is_file()
        );
        assert!(!root.join("journal.md").exists());
        assert!(server.editable_files.lock().unwrap().is_empty());
    }

    #[test]
    fn grouped_signs_share_a_size_and_ignore_dialogue_without_writes() {
        if !std::process::Command::new("ffmpeg")
            .arg("-filters")
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" ass "))
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("labels.ass");
        let path = file.to_str().unwrap();
        subtitle::create_ass(
            path,
            &subtitle::AssTemplateOptions {
                title: "Labels".into(),
                play_res_x: 640,
                play_res_y: 360,
                font_name: "Arial".into(),
                font_size: Some(24),
            },
        )
        .unwrap();
        let mut data = fs::read_to_string(&file).unwrap();
        let style = data
            .lines()
            .find(|line| line.starts_with("Style: Default,"))
            .unwrap();
        data = data.replace(
            style,
            &format!("{style}\n{}", style.replace("Default,", "SIGN,")),
        );
        for (style, text) in [
            ("SIGN", "a"),
            ("SIGN", "sample label"),
            ("Default", r"{\an5\pos(160,180)}Dialogue"),
        ] {
            data.push_str(&format!(
                "Dialogue: 0,0:00:01.00,0:00:02.00,{style},,0,0,0,,{text}\n"
            ));
        }
        fs::write(&file, &data).unwrap();
        let revision = serde_json::to_value(
            subtitle::get_event_with_context(path, 1, false, &[], 500).unwrap(),
        )
        .unwrap();
        let server = SubtitleServer::default();
        let make = |x| {
            server.analyze_typesetting(Parameters(
                serde_json::from_value(serde_json::json!({
                    "ass_path":path, "expected_revision":revision["revision"], "event_id":1,
                    "mode":"create","min_font_size":18,"max_font_size":42,"min_scale_x":90,
                    "group_targets":[
                        {"event_id":1,"target":{"x":40,"y":150,"width":240,"height":60}},
                        {"event_id":2,"target":{"x":x,"y":150,"width":156,"height":60}}
                    ]
                }))
                .unwrap(),
            ))
        };
        let good = make(360);
        let result = good
            .structured_content
            .as_ref()
            .expect("Expected grouped sign proposals");
        assert_eq!(result["fits"], true, "{result}");
        let labels = &result["group_proposals"];
        assert_eq!(labels["1"], result["proposal"]);
        assert_eq!(labels["1"]["font_size"], labels["2"]["font_size"]);
        assert!(
            labels["2"]["raw_text"]
                .as_str()
                .unwrap()
                .ends_with("SAMPLE LABEL")
        );
        let conflict = make(82);
        if let Some(report) = conflict.structured_content {
            assert_eq!(report["fits"], false, "{report}");
            assert!(report.get("group_proposals").is_none());
            assert!(report.get("proposal").is_none());
        } else {
            assert_eq!(conflict.is_error, Some(true));
        }
        assert_eq!(fs::read_to_string(file).unwrap(), data);
        assert!(server.editable_files.lock().unwrap().is_empty());
    }

    #[test]
    fn server_identity_matches_package_metadata() {
        let info = SubtitleServer::default().get_info();
        assert_eq!(info.server_info.name, env!("CARGO_PKG_NAME"));
        assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
        assert!(info.capabilities.tools.is_some());
        assert!(info.instructions.is_some());
    }

    #[test]
    fn mcp_edits_require_a_backup_before_editing_original() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.ass");
        let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Original\n";
        fs::write(&source, original).unwrap();
        let source_path = source.to_str().unwrap().to_owned();
        let revision = serde_json::to_value(
            subtitle::get_event_with_context(&source_path, 1, false, &[], 500).unwrap(),
        )
        .unwrap()["revision"]
            .as_str()
            .unwrap()
            .to_owned();
        let server = SubtitleServer::default();
        let denied = server.replace_text(Parameters(ReplaceArgs {
            path: source_path.clone(),
            id: 1,
            expected_revision: revision.clone(),
            visible_text: "Changed".into(),
        }));
        assert_eq!(denied.is_error, Some(true));
        let denied_segment = server.replace_segment(Parameters(SegmentArgs {
            path: source_path.clone(),
            id: 1,
            expected_revision: revision.clone(),
            old_text: "Original".into(),
            new_text: "Changed".into(),
        }));
        assert_eq!(denied_segment.is_error, Some(true));
        let denied_batch = server.replace_text_batch(Parameters(BatchArgs {
            path: source_path.clone(),
            expected_revision: revision.clone(),
            edits: vec![BatchEditArgs {
                id: 1,
                visible_text: "Changed".into(),
            }],
        }));
        assert_eq!(denied_batch.is_error, Some(true));
        assert_eq!(fs::read_to_string(&source).unwrap(), original);

        let created = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
            source_path: source_path.clone(),
        }));
        assert_ne!(created.is_error, Some(true));
        let data = created.structured_content.unwrap();
        let editable_path = data["editable_path"].as_str().unwrap().to_owned();
        let backup_path = data["backup_path"].as_str().unwrap().to_owned();
        let prepared_revision = data["revision"].as_str().unwrap().to_owned();
        assert_eq!(
            std::path::Path::new(&editable_path),
            fs::canonicalize(&source_path).unwrap()
        );
        assert_eq!(fs::read_to_string(&backup_path).unwrap(), original);
        assert!(server.require_editable_file(&backup_path).is_err());
        let edited = server.clone().replace_text(Parameters(ReplaceArgs {
            path: editable_path.clone(),
            id: 1,
            expected_revision: prepared_revision,
            visible_text: "Changed".into(),
        }));
        assert_ne!(edited.is_error, Some(true));
        let autosave_path = edited.structured_content.unwrap()["autosave_path"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(fs::read_to_string(&autosave_path).unwrap(), original);
        assert!(server.require_editable_file(&autosave_path).is_err());
        assert!(fs::read_to_string(&source).unwrap().contains("Changed"));
        assert_eq!(fs::read_to_string(&backup_path).unwrap(), original);
        let next = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
            source_path: editable_path.clone(),
        }));
        assert_ne!(next.is_error, Some(true));
        let next_backup = next.structured_content.unwrap()["backup_path"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_ne!(
            std::path::Path::new(&next_backup),
            std::path::Path::new(&backup_path)
        );
        assert!(fs::read_to_string(next_backup).unwrap().contains("Changed"));
        assert!(server.require_editable_file(&editable_path).is_ok());
    }

    #[test]
    fn mcp_group_edit_requires_backup_and_updates_all_occurrences() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.ass");
        let original = "[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Hello\nDialogue: 0:00:03.00,0:00:04.00,Sign,{\\fnMarker}Hello\n";
        fs::write(&source, original).unwrap();
        let source_path = source.to_str().unwrap().to_owned();
        let server = SubtitleServer::default();
        let listed = server.list_text_groups(Parameters(ListGroupsArgs {
            path: source_path.clone(),
            offset: 0,
            limit: None,
            query: None,
            query_regex: false,
        }));
        assert_ne!(listed.is_error, Some(true));
        let listing = listed.structured_content.unwrap();
        assert_eq!(listing["groups"][0]["occurrences"], 2);
        let denied = server.replace_text_group(Parameters(ReplaceGroupArgs {
            path: source_path.clone(),
            group_id: 1,
            expected_revision: listing["revision"].as_str().unwrap().to_owned(),
            source_text: "Hello".into(),
            translated_text: "Olá".into(),
        }));
        assert_eq!(denied.is_error, Some(true));
        let prepared = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
            source_path: source_path.clone(),
        }));
        let backup = prepared.structured_content.unwrap();
        let editable = backup["editable_path"].as_str().unwrap();
        let changed = server.replace_text_group(Parameters(ReplaceGroupArgs {
            path: editable.to_owned(),
            group_id: 1,
            expected_revision: backup["revision"].as_str().unwrap().to_owned(),
            source_text: "Hello".into(),
            translated_text: "Olá".into(),
        }));
        assert_ne!(changed.is_error, Some(true));
        assert_eq!(
            fs::read_to_string(backup["backup_path"].as_str().unwrap()).unwrap(),
            original
        );
        assert_eq!(
            fs::read_to_string(editable).unwrap().matches("Olá").count(),
            2
        );
    }

    #[test]
    fn empty_ass_is_registered_and_existing_destination_is_preserved() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("new.ass");
        let server = SubtitleServer::default();
        let args = CreateAssArgs {
            destination_path: destination.display().to_string(),
            title: "Untitled".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Noto Sans CJK JP".into(),
            font_size: None,
        };
        let created = server.create_ass(Parameters(args));
        assert_ne!(created.is_error, Some(true));
        let result = created.structured_content.unwrap();
        let working = result["working_path"].as_str().unwrap();
        assert_eq!(result["total_events"], 0);
        assert!(server.require_editable_file(working).is_ok());
        let original = fs::read_to_string(working).unwrap();
        let repeated = server.create_ass(Parameters(CreateAssArgs {
            destination_path: destination.display().to_string(),
            title: "Different".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Noto Sans CJK JP".into(),
            font_size: None,
        }));
        assert_eq!(repeated.is_error, Some(true));
        assert_eq!(fs::read_to_string(working).unwrap(), original);
    }

    #[test]
    fn create_ass_uses_lato_when_font_is_omitted() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("default.ass");
        let args: CreateAssArgs = serde_json::from_value(serde_json::json!({
            "destination_path": destination.display().to_string()
        }))
        .unwrap();
        let server = SubtitleServer::default();
        let result = server.create_ass(Parameters(args));
        assert_ne!(result.is_error, Some(true));
        let content = fs::read_to_string(destination).unwrap();
        assert!(content.contains("Style: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1"));
    }

    #[test]
    fn mcp_inserts_from_srt_only_into_registered_ass() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.srt");
        let destination = directory.path().join("new.ass");
        fs::write(&source, "1\n00:00:01,000 --> 00:00:02,000\nこんにちは\n").unwrap();
        let created = subtitle::create_ass(
            destination.to_str().unwrap(),
            &subtitle::AssTemplateOptions {
                title: "Untitled".into(),
                play_res_x: 1920,
                play_res_y: 1080,
                font_name: "Noto Sans CJK JP".into(),
                font_size: None,
            },
        )
        .unwrap();
        let server = SubtitleServer::default();
        let args = InsertEventsArgs {
            destination_path: created.working_path.clone(),
            expected_revision: created.revision.clone(),
            source_path: source.display().to_string(),
            source_ids: vec![1],
        };
        let denied = server.insert_events_from_source(Parameters(args));
        assert_eq!(denied.is_error, Some(true));
        assert_eq!(
            fs::read_to_string(&destination)
                .unwrap()
                .matches("Dialogue:")
                .count(),
            0
        );
        server
            .register_editable_file(&created.working_path)
            .unwrap();
        let allowed = server.insert_events_from_source(Parameters(InsertEventsArgs {
            destination_path: created.working_path,
            expected_revision: created.revision,
            source_path: source.display().to_string(),
            source_ids: vec![1],
        }));
        assert_ne!(allowed.is_error, Some(true));
        assert!(
            fs::read_to_string(&destination)
                .unwrap()
                .contains("こんにちは")
        );
    }

    #[test]
    fn mcp_creates_ass_events_only_in_registered_files() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("new.ass");
        let server = SubtitleServer::default();
        let created = server.create_ass(Parameters(CreateAssArgs {
            destination_path: destination.display().to_string(),
            title: "Untitled".into(),
            play_res_x: 1920,
            play_res_y: 1080,
            font_name: "Lato".into(),
            font_size: None,
        }));
        assert_ne!(created.is_error, Some(true));
        let created = created.structured_content.unwrap();
        let working = created["working_path"].as_str().unwrap().to_owned();
        let revision = created["revision"].as_str().unwrap().to_owned();
        let unregistered = directory.path().join("unregistered.ass");
        fs::write(&unregistered, "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n").unwrap();
        let denied = server.create_ass_events(Parameters(CreateAssEventsArgs {
            destination_path: unregistered.display().to_string(),
            expected_revision: revision.clone(),
            events: vec![CreateAssEventArgs {
                start: "0:00:01.00".into(),
                end: "0:00:02.00".into(),
                text: "Hello".into(),
                style: None,
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
            }],
        }));
        assert_eq!(denied.is_error, Some(true));
        let allowed = server.create_ass_events(Parameters(CreateAssEventsArgs {
            destination_path: working.clone(),
            expected_revision: revision,
            events: vec![CreateAssEventArgs {
                start: "0:00:01.00".into(),
                end: "0:00:02.00".into(),
                text: "Hello".into(),
                style: None,
                layer: None,
                name: None,
                margin_l: None,
                margin_r: None,
                margin_v: None,
                effect: None,
            }],
        }));
        assert_ne!(allowed.is_error, Some(true));
        let result = allowed.structured_content.unwrap();
        assert_eq!(result["events"][0]["id"], 1);
        assert!(result["autosave_path"].as_str().is_some());
        assert!(
            fs::read_to_string(working)
                .unwrap()
                .contains("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello")
        );
    }

    #[test]
    fn mcp_ass_event_updates_require_preparation() {
        use sha2::Digest;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("existing.ass");
        let original = "[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Lato\n[Events]\nFormat: Start, End, Style, Text\nDialogue: 0:00:01.00,0:00:02.00,Default,Hello\n";
        fs::write(&path, original).unwrap();
        let server = SubtitleServer::default();
        let args = serde_json::json!({
            "path": path.display().to_string(),
            "expected_revision": format!("{:x}", sha2::Sha256::digest(original.as_bytes())),
            "patches": [{"id": 1, "start": "0:00:01.20"}]
        });
        let denied =
            server.update_ass_events(Parameters(serde_json::from_value(args.clone()).unwrap()));
        assert_eq!(denied.is_error, Some(true));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let prepared = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
            source_path: path.display().to_string(),
        }));
        assert_ne!(prepared.is_error, Some(true));
        let allowed = server.update_ass_events(Parameters(serde_json::from_value(args).unwrap()));
        assert_ne!(allowed.is_error, Some(true));
        assert!(fs::read_to_string(path).unwrap().contains("0:00:01.20"));
    }

    #[test]
    fn complementary_placement_preserves_source_and_returns_only_lettering() {
        use serde_json::json;
        use std::process::Command;

        if !Command::new("ffmpeg")
            .arg("-filters")
            .output()
            .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(" ass "))
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("card.mkv");
        let file = dir.path().join("labels.ass");
        let filter = "color=white:size=480x270:rate=25:duration=1,drawbox=x=80:y=90:w=60:h=24:color=black:t=fill,drawbox=x=340:y=90:w=60:h=24:color=black:t=fill,drawbox=x=110:y=126:w=34:h=36:color=black:t=fill";
        assert!(
            Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", filter, "-c:v", "ffv1"])
                .arg(&video)
                .status()
                .unwrap()
                .success()
        );
        let path = file.to_str().unwrap();
        subtitle::create_ass(
            path,
            &subtitle::AssTemplateOptions {
                title: "Labels".into(),
                play_res_x: 480,
                play_res_y: 270,
                font_name: "Arial".into(),
                font_size: Some(20),
            },
        )
        .unwrap();
        let mut script = fs::read_to_string(path).unwrap();
        let style = script
            .lines()
            .find(|s| s.starts_with("Style: Default,"))
            .unwrap();
        script = script.replace(
            style,
            &format!("{style}\n{}", style.replace("Default,", "SIGN,")),
        );
        for (style, text) in [
            ("SIGN", "day"),
            ("SIGN", "night"),
            ("Default", r"{\an5\pos(110,148)}Speech"),
        ] {
            script.push_str(&format!(
                "Dialogue: 0,0:00:00.00,0:00:00.96,{style},,0,0,0,,{text}\n"
            ));
        }
        script.push_str("Dialogue: 0,0:00:02.00,0:00:03.00,SIGN,,0,0,0,,{\\an5\\pos(115,135)\\q2\\fs12\\fsp1}EARLIER\n");
        fs::write(path, &script).unwrap();
        let revision =
            serde_json::to_value(subtitle::inspect_ass(path).unwrap()).unwrap()["revision"].clone();
        let server = SubtitleServer::default();
        let run = |mut options: serde_json::Value| {
            options.as_object_mut().unwrap().extend(
                json!({
                    "ass_path":path,"expected_revision":revision,"event_id":1,"mode":"create",
                    "video_path":video,"complementary":true
                })
                .as_object()
                .unwrap()
                .clone(),
            );
            server
                .analyze_typesetting(Parameters(serde_json::from_value(options).unwrap()))
                .structured_content
                .unwrap()
        };
        let left = json!({"x":50,"y":80,"width":120,"height":44});
        let right = json!({"x":310,"y":80,"width":120,"height":44});
        let single = run(json!({"target":left}));
        assert_eq!(single["fits"], true, "{single}");
        assert_eq!(single["source_target"], left);
        let recurring = run(json!({"target":left,"reference_id":4}));
        assert_eq!(recurring["fits"], true, "{recurring}");
        let raw = recurring["proposal"]["raw_text"].as_str().unwrap();
        assert!(
            raw.contains(r"\pos(115,135)") && raw.contains(r"\fs12\fsp1") && raw.ends_with("DAY"),
            "{raw}"
        );
        let smaller = run(json!({"target":left,"reference_id":4,"max_font_size":10}));
        assert_eq!(smaller["proposal"]["font_size"], 10, "{smaller}");
        assert!(
            smaller["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w.as_str().unwrap().contains("reduced reference size"))
        );
        assert!(single.get("mask").is_none());
        assert!(
            single["proposal"]["raw_text"]
                .as_str()
                .unwrap()
                .ends_with("DAY")
        );
        let plan = run(json!({"batch":[
            {"event_id":1,"mask_target":left,"group":"time"},
            {"event_id":2,"mask_target":right,"group":"time"}
        ]}));
        assert_eq!(plan["fits"], true, "{plan}");
        let labels = &plan["batch_results"];
        let day = &labels["1"];
        assert!(day["appearance"].get("outline_rgb").is_none(), "{day}");
        assert!(
            day["proposal"]["raw_text"]
                .as_str()
                .unwrap()
                .contains(r"\bord0")
        );
        assert!(labels["2"]["appearance"].get("outline_rgb").is_none());
        assert_eq!(day["target"]["y"], labels["2"]["target"]["y"]);
        assert!(day["target"]["y"].as_u64().unwrap() < 80);
        assert_eq!(
            day["target"]["x"].as_u64().unwrap() + day["target"]["width"].as_u64().unwrap() / 2,
            110
        );
        assert_eq!(
            labels["1"]["proposal"]["font_size"],
            labels["2"]["proposal"]["font_size"]
        );
        for (id, source) in [("1", left.clone()), ("2", right)] {
            let label = &labels[id];
            assert_eq!(label["source_target"], source);
            assert!(label.get("mask").is_none());
            let b = &label["bounds"];
            let disjoint = |axis: &str, length: &str| {
                let x = b[axis].as_u64().unwrap();
                let a = source[axis].as_u64().unwrap();
                x + b[length].as_u64().unwrap() <= a || a + source[length].as_u64().unwrap() <= x
            };
            assert!(disjoint("x", "width") || disjoint("y", "height"));
        }
        let full_frame = json!({"x":0,"y":0,"width":480,"height":270});
        let fallback = run(json!({"target":full_frame}));
        assert_eq!(fallback["fits"], true, "{fallback}");
        let target = &fallback["target"];
        assert_eq!(
            target["x"].as_u64().unwrap() + target["width"].as_u64().unwrap() / 2,
            240
        );
        assert!(target["y"].as_u64().unwrap() < 20, "{fallback}");
        assert!(
            fallback["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|warning| { warning.as_str().unwrap().contains("top-center placement") })
        );
        for invalid in [
            json!({"target":left,"reference_id":2}),
            json!({"target":left,"reference_id":3}),
            json!({"target":left,"reference_id":4,"min_font_size":16}),
            json!({"target":left,"generate_mask":true}),
            json!({"target":left,"track_motion":true}),
        ] {
            let result = run(invalid);
            assert!(
                result.get("error").is_some() || result["fits"] == false,
                "{result}"
            );
            assert!(result.get("proposal").is_none());
        }
        assert_eq!(fs::read_to_string(path).unwrap(), script);
        assert!(server.editable_files.lock().unwrap().is_empty());
    }

    #[test]
    fn mcp_timing_analysis_and_apply_require_preparation() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("timing.ass");
        let original = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Lato,80,&H00F8F8F8,&H000000FF,&H00000000,&H96000000,-1,0,0,0,100,100,0,0,1,3.75,2.25,2,120,120,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:04.21,0:00:05.13,Default,,0,0,0,,Hello\n";
        fs::write(&path, original).unwrap();
        let server = SubtitleServer::default();
        let analyzed = server.analyze_timing(Parameters(
            serde_json::from_value(serde_json::json!({
                "path": path.display().to_string(),
                "fps": "24000/1001",
                "shot_boundary_frames": [100, 124]
            }))
            .unwrap(),
        ));
        assert_ne!(analyzed.is_error, Some(true));
        let analysis = analyzed.structured_content.unwrap();
        let revision = analysis["revision"].as_str().unwrap().to_owned();
        let proposal = &analysis["proposals"][0];
        assert_eq!(proposal["proposed_start_frame"], 100);
        assert_eq!(proposal["proposed_end_frame"], 124);

        let apply_args = serde_json::json!({
            "path": path.display().to_string(),
            "expected_revision": revision,
            "patches": [{
                "id": proposal["id"],
                "start": proposal["proposed_start"],
                "end": proposal["proposed_end"]
            }]
        });
        let denied = server.apply_timing(Parameters(
            serde_json::from_value(apply_args.clone()).unwrap(),
        ));
        assert_eq!(denied.is_error, Some(true));

        let prepared = server.prepare_subtitle(Parameters(PrepareSubtitleArgs {
            source_path: path.display().to_string(),
        }));
        assert_ne!(prepared.is_error, Some(true));

        let allowed = server.apply_timing(Parameters(serde_json::from_value(apply_args).unwrap()));
        assert_ne!(allowed.is_error, Some(true));
    }
}

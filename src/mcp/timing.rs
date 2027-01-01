use super::*;
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct AnalyzeTimingArgs {
    pub(super) path: String,
    #[serde(default)]
    pub(super) fps: Option<String>,
    #[serde(default)]
    pub(super) frame_times_ms: Vec<f64>,
    #[serde(default)]
    pub(super) timecodes_path: Option<String>,
    #[serde(default)]
    pub(super) video_path: Option<String>,
    #[serde(default = "default_scene_threshold")]
    pub(super) scene_threshold: f64,
    #[serde(default)]
    pub(super) shot_boundary_frames: Vec<usize>,
    #[serde(default)]
    pub(super) shot_boundary_ms: Vec<f64>,
    #[serde(default)]
    pub(super) keyframes_path: Option<String>,
    #[serde(default)]
    pub(super) video_offset_ms: i64,
    #[serde(default = "default_window_frames")]
    pub(super) start_window_frames: usize,
    #[serde(default = "default_window_frames")]
    pub(super) end_window_frames: usize,
    #[serde(default = "default_max_gap_frames")]
    pub(super) max_gap_frames: usize,
    #[serde(default)]
    pub(super) target_gap_frames: usize,
    #[serde(default = "default_min_duration_ms")]
    pub(super) min_duration_ms: u64,
    #[serde(default)]
    pub(super) style_filter: Option<Vec<String>>,
    #[serde(default)]
    pub(super) include_all_styles: bool,
}

pub(super) fn default_window_frames() -> usize {
    4
}

pub(super) fn default_max_gap_frames() -> usize {
    3
}

pub(super) fn default_min_duration_ms() -> u64 {
    400
}

pub(super) fn default_scene_threshold() -> f64 {
    0.35
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct TimingPatchArgs {
    pub(super) id: usize,
    pub(super) start: String,
    pub(super) end: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct ApplyTimingArgs {
    pub(super) path: String,
    pub(super) expected_revision: String,
    pub(super) patches: Vec<TimingPatchArgs>,
}

#[tool_router(router=timing_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Analyze ASS, SRT, or WebVTT subtitle timing against frame timestamps and shot boundaries without modifying any file. Proposes frame-accurate start/end snaps to nearby shot boundaries and short-gap closing between consecutive dialogue events. Supply one frame timeline (fps, frame_times_ms, timecodes_path, or video_path) and optional shot boundaries (shot_boundary_frames, shot_boundary_ms, keyframes_path, or video_path scene detection). When video_path is used, detected shot boundaries and timecodes are cached in a sibling .keyframes directory next to the subtitle. Returns proposed changes, frame indices, rules applied, and skipped reasons."
    )]
    pub(super) fn analyze_timing(
        &self,
        Parameters(args): Parameters<AnalyzeTimingArgs>,
    ) -> CallToolResult {
        let options = crate::timing::TimingAnalysisOptions {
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
        tool_result(crate::timing::analyze_timing(&args.path, &options))
    }

    #[tool(
        description = "Atomically apply reviewed timing proposals (id, start, end) to a registered editable ASS subtitle prepared by prepare_subtitle or created by create_ass. Requires expected_revision, validates every timing patch before writing, preserves all other fields and tags, and writes an autosave."
    )]
    pub(super) fn apply_timing(
        &self,
        Parameters(args): Parameters<ApplyTimingArgs>,
    ) -> CallToolResult {
        if let Err(message) = self.require_editable_file(&args.path) {
            return tool_error(message);
        }
        let patches = args
            .patches
            .into_iter()
            .map(|p| crate::timing::TimingPatch {
                id: p.id,
                start: p.start,
                end: p.end,
            })
            .collect::<Vec<_>>();
        tool_result(crate::timing::apply_timing(
            &args.path,
            &args.expected_revision,
            &patches,
        ))
    }
}

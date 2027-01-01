mod analysis;
mod apply;

#[cfg(test)]
mod tests;
pub use analysis::analyze_timing;
pub(crate) use analysis::format_ass_time_us;
pub use apply::apply_timing;
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct TimingAnalysisOptions {
    pub fps: Option<String>,
    pub frame_times_ms: Vec<f64>,
    pub timecodes_path: Option<String>,
    pub video_path: Option<String>,
    pub scene_threshold: f64,
    pub shot_boundary_frames: Vec<usize>,
    pub shot_boundary_ms: Vec<f64>,
    pub keyframes_path: Option<String>,
    pub video_offset_ms: i64,
    pub start_window_frames: usize,
    pub end_window_frames: usize,
    pub max_gap_frames: usize,
    pub target_gap_frames: usize,
    pub min_duration_ms: u64,
    pub style_filter: Option<Vec<String>>,
    pub include_all_styles: bool,
}

impl Default for TimingAnalysisOptions {
    fn default() -> Self {
        Self {
            fps: None,
            frame_times_ms: Vec::new(),
            timecodes_path: None,
            video_path: None,
            scene_threshold: 0.35,
            shot_boundary_frames: Vec::new(),
            shot_boundary_ms: Vec::new(),
            keyframes_path: None,
            video_offset_ms: 0,
            start_window_frames: 4,
            end_window_frames: 4,
            max_gap_frames: 3,
            target_gap_frames: 0,
            min_duration_ms: 400,
            style_filter: None,
            include_all_styles: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TimingPatch {
    pub id: usize,
    pub start: String,
    pub end: String,
}

#[derive(Debug, Serialize)]
pub struct TimingProposal {
    pub id: usize,
    pub style: String,
    pub visible_text: String,
    pub original_start: String,
    pub original_end: String,
    pub proposed_start: String,
    pub proposed_end: String,
    pub original_start_frame: usize,
    pub original_end_frame: usize,
    pub proposed_start_frame: usize,
    pub proposed_end_frame: usize,
    pub rules_applied: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct TimingSkipped {
    pub id: usize,
    pub style: String,
    pub reason: &'static str,
}

#[derive(Debug, Serialize)]
pub struct TimingAnalysisResult {
    pub revision: String,
    pub format: &'static str,
    pub timeline_source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyframes_cache_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timecodes_cache_path: Option<String>,
    pub total_events: usize,
    pub analyzed_events: usize,
    pub shot_boundary_count: usize,
    pub proposals: Vec<TimingProposal>,
    pub skipped: Vec<TimingSkipped>,
}

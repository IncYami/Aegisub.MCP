use crate::fonts;
use crate::subtitle::ass::{lines as ass_lines, properties as global};
use crate::subtitle::{Document, Result, error};
use crate::typesetting::mask::plan as mask_plan;
use crate::video::{frames, render};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
mod analysis;
mod fitting;
#[cfg(test)]
mod tests;
pub use analysis::analyze_typesetting;
use fitting::*;
mod batch;
mod collision;
mod continuity;
mod detection;
mod expansion;
mod family;
mod mask;
mod motion;
mod pipeline;
mod temporal;
mod typography;
mod visibility;
pub use batch::BatchItem;

#[derive(Clone, Copy, Debug, Default, Deserialize, schemars::JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TypesettingMode {
    #[default]
    Inspect,
    Adapt,
    Create,
}

#[derive(Clone, Debug, PartialEq, Deserialize, schemars::JsonSchema, Serialize)]
pub struct TargetRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema, Serialize)]
pub struct GroupTarget {
    pub event_id: usize,
    pub target: TargetRect,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypesettingArgs {
    pub ass_path: String,
    /// Optional directory of trusted local fonts. Use the same directory for previews.
    pub fonts_dir: Option<String>,
    /// Font families to compare against the video source in create mode.
    #[serde(default)]
    pub font_candidates: Option<Vec<String>>,
    /// Additional sign style names. Defaults include SIGN, SIGNS, TS and Typesetting.
    #[serde(default)]
    pub sign_styles: Vec<String>,
    /// Minimum gap between signs in PlayRes units. Default: 0.
    #[serde(default)]
    pub collision_padding: u32,
    /// Exclude only intentional overlaps, such as the selected sign's own mask.
    #[serde(default)]
    pub allow_overlap_ids: Vec<usize>,
    pub expected_revision: String,
    pub event_id: usize,
    /// Create one coordinated typography proposal for these events. The first event must match event_id.
    #[serde(default)]
    pub group_targets: Vec<GroupTarget>,
    /// Plan 1 to 16 static signs together in create mode. Set video_path and either generate_mask or complementary.
    pub batch: Option<Vec<BatchItem>>,
    /// Use a known rectangle in PlayRes units or supply video_path for detection.
    pub target: Option<TargetRect>,
    pub video_path: Option<String>,
    /// Track one sign across seven video samples. Use only with create or inspect.
    #[serde(default)]
    pub track_motion: bool,
    /// Check one sign against cached frame timestamps, cuts and visible lettering. May create .keyframes.
    #[serde(default)]
    pub temporal: bool,
    /// Propose a base drawing and optional overlays for static gradients and fine textures.
    #[serde(default)]
    pub generate_mask: bool,
    /// Place translated lettering near the source sign without a mask.
    #[serde(default)]
    pub complementary: bool,
    /// For one complementary sign, reuse the style and anchor of a static sign from another scene.
    pub reference_id: Option<usize>,
    /// Optional source lettering bounds in PlayRes units. Defaults to the selected region.
    pub mask_target: Option<TargetRect>,
    /// Optional 1-based candidate ID from the same video and sample.
    pub region_id: Option<usize>,
    /// Inspect static masks for several confirmed IDs at the same sample. Set generate_mask.
    pub region_ids: Option<Vec<usize>>,
    /// Sample within the event on the subtitle timeline. Defaults to the midpoint.
    pub sample_ms: Option<u64>,
    #[serde(default)]
    pub offset_ms: i64,
    /// For create only, allow a narrower width if no font size fits. Use 90 to 100 percent.
    pub min_scale_x: Option<u32>,
    pub min_font_size: Option<u32>,
    pub max_font_size: Option<u32>,
    #[serde(default)]
    pub mode: TypesettingMode,
}

#[derive(Clone, Debug, Serialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct TypesettingProposal {
    pub raw_text: String,
    pub id: usize,
    pub font_size: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct TypesettingResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temporal: Option<temporal::Report>,
    pub revision: String,
    pub event_id: usize,
    pub mode: TypesettingMode,
    pub target: Option<TargetRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_target: Option<TargetRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detection: Option<detection::Detection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<motion::Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask: Option<mask_plan::Proposal>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub masks: std::collections::BTreeMap<usize, mask_plan::Proposal>,
    pub bounds: Option<PixelRect>,
    pub fits: bool,
    pub sample_ms: u64,
    pub clipping_risk: bool,
    pub overlaps: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<TypesettingProposal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_variant: Option<fonts::FontVariant>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub group_proposals: std::collections::BTreeMap<usize, TypesettingProposal>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub batch_results: std::collections::BTreeMap<usize, pipeline::Placement>,
    pub warnings: Vec<String>,
}

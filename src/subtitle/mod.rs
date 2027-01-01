use serde::Serialize;
use std::collections::BTreeMap;

pub(crate) mod ass;
mod audit;
mod automation;
pub(crate) mod autosave;
pub(crate) mod context;
mod document;
pub(crate) mod edit;
mod error;
mod event;
mod group;
pub(crate) mod query;
pub(crate) mod timed_text;

pub use ass::create::create_ass;
pub use ass::events::{NewAssEvent, create_ass_events};
pub use ass::import::insert_events_from_source;
pub use ass::mutation::{
    AssEventPatch, delete_ass_events, move_ass_event, restore_ass_version, update_ass_events,
};
pub use ass::properties::{StyleChange, inspect_ass, update_ass};
pub use audit::{AuditPolicy, audit_subtitle};
pub use autosave::prepare_subtitle;
pub(crate) use document::Document;
pub use edit::{replace_segment, replace_text, replace_text_batch};
pub use error::SubtitleError;
pub(crate) use error::{Result, error};
pub(crate) use event::{Event, SubtitleFormat};
pub use group::{list_text_groups, replace_text_group};
pub use query::{EventFilters, get_event_with_options, list_events_filtered};
#[cfg(test)]
pub use query::{get_event_with_context, list_events_with_context};

#[derive(Serialize)]
pub struct EventView {
    id: usize,
    format: SubtitleFormat,
    start: String,
    end: String,
    style: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<AssEventMetadata>,
    visible_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    raw_text: Option<String>,
    editable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_only_reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contexts: Option<BTreeMap<String, Vec<ContextMatch>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_diagnostics: Option<BTreeMap<String, ContextDiagnostic>>,
}

#[derive(Serialize)]
pub struct AssEventMetadata {
    layer: Option<String>,
    name: Option<String>,
    margin_l: Option<String>,
    margin_r: Option<String>,
    margin_v: Option<String>,
    effect: Option<String>,
}

#[derive(Default)]
pub struct ContextTrack {
    pub kind: Option<String>,
    pub name: String,
    pub path: String,
    pub styles: Vec<String>,
    pub offset_ms: i64,
}

#[derive(Serialize)]
pub struct ContextMatch {
    source_id: usize,
    start: String,
    end: String,
    text: String,
    style: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    layer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    kind: &'static str,
    method: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    overlap_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    distance_ms: Option<u64>,
}

#[derive(Serialize)]
pub struct ContextDiagnostic {
    status: &'static str,
    candidate_ids: Vec<usize>,
    withheld_ids: Vec<usize>,
}

#[derive(Serialize)]
pub struct ListResult {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    context_revisions: BTreeMap<String, String>,
    revision: String,
    total_events: usize,
    matched_events: usize,
    offset: usize,
    events: Vec<EventView>,
}

#[derive(Serialize)]
pub struct TextGroupMember {
    id: usize,
    format: SubtitleFormat,
    start: String,
    end: String,
    style: String,
    editable: bool,
    automatic_apply: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_only_reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    group_apply_reason: Option<&'static str>,
}

#[derive(Serialize)]
pub struct TextGroupView {
    group_id: usize,
    source_text: String,
    occurrences: usize,
    automatic_apply: bool,
    members: Vec<TextGroupMember>,
}

#[derive(Serialize)]
pub struct TextGroupsResult {
    revision: String,
    total_events: usize,
    total_groups: usize,
    matched_groups: usize,
    offset: usize,
    groups: Vec<TextGroupView>,
}

#[derive(Serialize)]
pub struct GetResult {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    context_revisions: BTreeMap<String, String>,
    revision: String,
    event: EventView,
}

#[derive(Serialize)]
pub struct ReplaceResult {
    previous_revision: String,
    revision: String,
    autosave_path: String,
    event: EventView,
}

pub struct TextEdit {
    pub id: usize,
    pub visible_text: String,
}

#[derive(Serialize)]
pub struct BatchResult {
    pub(crate) previous_revision: String,
    pub(crate) revision: String,
    autosave_path: String,
    events: Vec<EventView>,
}

#[derive(Serialize)]
pub struct PreparedSubtitleResult {
    pub(crate) editable_path: String,
    pub(crate) backup_path: String,
    pub(crate) revision: String,
    pub(crate) total_events: usize,
}

pub struct AssTemplateOptions {
    pub title: String,
    pub play_res_x: u32,
    pub play_res_y: u32,
    pub font_name: String,
    pub font_size: Option<u32>,
}

#[derive(Serialize)]
pub struct AssCreationResult {
    pub(crate) working_path: String,
    pub(crate) revision: String,
    pub(crate) total_events: usize,
    pub(crate) play_res_x: u32,
    pub(crate) play_res_y: u32,
}

#[derive(Serialize)]
pub struct InsertEventsResult {
    pub(crate) previous_revision: String,
    pub(crate) revision: String,
    autosave_path: String,
    source_revision: String,
    events: Vec<EventView>,
}

#[cfg(test)]
mod tests;
#[cfg(all(test, windows))]
mod windows_tests;

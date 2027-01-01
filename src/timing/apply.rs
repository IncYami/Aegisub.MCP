use super::TimingPatch;
use crate::subtitle::{
    Result,
    ass::mutation::{AssEventPatch, AssUpdateResult, update_ass_events},
    context::parse_ass_time,
    error,
};
use std::collections::HashSet;
pub fn apply_timing(
    path: &str,
    expected_revision: &str,
    patches: &[TimingPatch],
) -> Result<AssUpdateResult> {
    if patches.is_empty() {
        return Err(error("At least one timing patch is required"));
    }
    let mut seen = HashSet::new();
    let mut ass_patches = Vec::with_capacity(patches.len());
    for patch in patches {
        if !seen.insert(patch.id) {
            return Err(error(format!("Duplicate event ID {}", patch.id)));
        }
        let start_ms = parse_ass_time(&patch.start)
            .ok_or_else(|| error(format!("Invalid Start time for event {}", patch.id)))?;
        let end_ms = parse_ass_time(&patch.end)
            .ok_or_else(|| error(format!("Invalid End time for event {}", patch.id)))?;
        if end_ms <= start_ms {
            return Err(error(format!(
                "End must be after Start for event {}",
                patch.id
            )));
        }
        ass_patches.push(AssEventPatch {
            id: patch.id,
            start: Some(patch.start.clone()),
            end: Some(patch.end.clone()),
            style: None,
            layer: None,
            name: None,
            margin_l: None,
            margin_r: None,
            margin_v: None,
            effect: None,
            raw_text: None,
            allow_escape_changes: false,
        });
    }
    update_ass_events(path, expected_revision, &ass_patches)
}

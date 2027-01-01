use super::*;
#[tool_router(router=typesetting_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Measure an ASS sign and return placement proposals without editing the file. For one sign over time, opt in with temporal: true and video_path; select its region_id or use automatic detection. Temporal mode does not support batches, groups, or complementary placement. It uses the sibling .keyframes cache, generated on a miss and shared with analyze_timing. Results include start_frame, end_frame_exclusive, single_shot, and cache_hit, with an optional {id, start, end} patch for apply_timing. Fit previews describe the proposed interval. Review before applying, then recheck the revision and reanalyze. Preserve uncertain or cross-cut intervals; dialogue is untouched. For ordinary fitting, use target in PlayRes units or video_path for local detection. Use inspect to identify region IDs, create for approved plain sign text, and adapt only for an explicit resize. Use track_motion only for a sign moving within one shot. Use proposal.raw_text for contrast and placement. The proposed path can run above or below the source tracked by motion.tags. Temporal mode supports inspect and create, including track_motion when needed; it excludes masks, batches, groups, and complementary placement. Check proposals and previews before applying approved text with update_ass_events. Preserve master typesetting during translation."
    )]
    pub(super) fn analyze_typesetting(
        &self,
        Parameters(args): Parameters<crate::typesetting::TypesettingArgs>,
    ) -> CallToolResult {
        tool_result(crate::typesetting::analyze_typesetting(args))
    }
}

use super::*;
#[tool_router(router=video_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Render original video, transparent ASS subtitles, or a composite with FFmpeg. Supply expected_revision with ass_path. Use fonts_dir for trusted local ASS fonts. Request include_images only for visual checks. This tool leaves inputs intact."
    )]
    pub(super) fn render_frames(
        &self,
        Parameters(args): Parameters<crate::video::FrameArgs>,
    ) -> CallToolResult {
        use base64::Engine;
        match crate::video::render_frames(args) {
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
}

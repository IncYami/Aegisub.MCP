use super::*;
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct CollectFontsArgs {
    pub(super) ass_path: String,
    /// Inspect font coverage and plan copies without creating directories or files.
    #[serde(default)]
    pub(super) dry_run: bool,
    #[serde(default)]
    pub(super) destination_path: Option<String>,
}

#[tool_router(router=fonts_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Inspect ASS fonts. Set dry_run to true for a read-only preview. By default, copy matching installed files without changing their contents. Reads style fonts and inline font overrides, checks used glyphs with DirectWrite on Windows or Fontconfig on other platforms, and warns when a font or requested bold/italic face is missing. Copies original TTF, OTF, TTC, or OTC files once each with organized filenames; variable fonts and collections remain intact. Defaults to a fonts directory beside ass_path; destination_path may select another directory. Never edits the subtitle or overwrites existing font files. Returns copied files and structured warnings."
    )]
    pub(super) fn collect_fonts(
        &self,
        Parameters(args): Parameters<CollectFontsArgs>,
    ) -> CallToolResult {
        tool_result(crate::fonts::collect_fonts(
            &args.ass_path,
            args.destination_path.as_deref(),
            args.dry_run,
        ))
    }
}

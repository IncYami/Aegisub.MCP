use super::*;
use std::path::PathBuf;
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct InitializeProjectArgs {
    /// Absolute path to the project directory. Omit the .agents suffix.
    pub(super) project_path: PathBuf,
    /// Target editorial profile. Defaults to pt-BR.
    #[serde(default = "default_language")]
    pub(super) target_language: String,
    /// List missing files without creating any files or directories.
    #[serde(default)]
    pub(super) dry_run: bool,
}

pub(super) fn default_language() -> String {
    "pt-BR".into()
}

#[tool_router(router=project_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Initialize a subtitle project at an absolute project_path. Install AGENTS.md, four core skills with built-in quality checks, optional Notes, shared guides, a target_language profile (default pt-BR), and OKF 0.3 templates. Preserve existing files. Never create an episode Journal. Set dry_run to true for a preview. Report the root file status in agents_md and relative .agents paths in created, would_create, unchanged, and preserved."
    )]
    pub(super) fn initialize_project(
        &self,
        Parameters(args): Parameters<InitializeProjectArgs>,
    ) -> CallToolResult {
        match crate::project::initialize(&args.project_path, &args.target_language, args.dry_run) {
            Ok(result) => tool_result(Ok(result)),
            Err(message) => tool_error(message),
        }
    }
}

use super::*;
use std::path::PathBuf;
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct OkfArgs {
    /// Absolute path to a single OKF bundle, normally .agents/knowledge/<language-tag>.
    pub(super) bundle_path: PathBuf,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub(super) struct SearchOkfArgs {
    /// Absolute path to a single OKF bundle, normally .agents/knowledge/<language-tag>.
    pub(super) bundle_path: PathBuf,
    /// Literal text to find in concept metadata or body lines.
    pub(super) query: String,
    #[serde(default)]
    pub(super) offset: usize,
    /// Maximum number of matches, from 1 to 100. Defaults to 20.
    pub(super) limit: Option<usize>,
}

#[tool_router(router=okf_router, vis="pub(crate)")]
impl SubtitleServer {
    #[tool(
        description = "Search one local OKF 0.3 bundle without writing files. Match literal text case-insensitively. Check status, scope, and source form before using a result. Use offset and limit for pagination."
    )]
    pub(super) fn search_okf(&self, Parameters(args): Parameters<SearchOkfArgs>) -> CallToolResult {
        crate::okf::search(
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
    pub(super) fn validate_okf(&self, Parameters(args): Parameters<OkfArgs>) -> CallToolResult {
        crate::okf::validate(&args.bundle_path)
            .map(CallToolResult::structured)
            .unwrap_or_else(tool_error)
    }
}

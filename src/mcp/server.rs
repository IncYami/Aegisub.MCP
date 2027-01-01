use rmcp::{ServerHandler, tool_handler};
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
pub(crate) struct SubtitleServer {
    pub(super) editable_files: Arc<Mutex<HashSet<PathBuf>>>,
}

impl SubtitleServer {
    pub(super) fn register_editable_file(&self, path: &str) -> Result<(), String> {
        let path =
            fs::canonicalize(path).map_err(|e| format!("Cannot resolve editable subtitle: {e}"))?;
        if path
            .components()
            .any(|component| component.as_os_str() == ".autosave")
        {
            return Err("Files inside .autosave cannot be edited".to_owned());
        }
        self.editable_files
            .lock()
            .map_err(|_| "Editable file registry is unavailable".to_owned())?
            .insert(path);
        Ok(())
    }

    pub(super) fn require_editable_file(&self, path: &str) -> Result<(), String> {
        let canonical =
            fs::canonicalize(path).map_err(|e| format!("Cannot resolve editable file: {e}"))?;
        if canonical
            .components()
            .any(|component| component.as_os_str() == ".autosave")
        {
            return Err("Files inside .autosave cannot be edited".to_owned());
        }
        let registered = self
            .editable_files
            .lock()
            .map_err(|_| "Editable file registry is unavailable".to_owned())?
            .contains(&canonical);
        if registered {
            Ok(())
        } else {
            Err("Edits require a subtitle prepared by prepare_subtitle or created by create_ass in this server session".to_owned())
        }
    }
}

impl SubtitleServer {
    fn tool_router() -> rmcp::handler::server::router::tool::ToolRouter<Self> {
        Self::okf_router()
            + Self::project_router()
            + Self::fonts_router()
            + Self::subtitle_prepare_router()
            + Self::video_router()
            + Self::typesetting_router()
            + Self::ass_router()
            + Self::subtitle_router()
            + Self::timing_router()
    }
}
#[tool_handler(router=Self::tool_router())]
impl ServerHandler for SubtitleServer {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(rmcp::model::ServerCapabilities::builder().enable_tools().build())
            .with_server_info(rmcp::model::Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(concat!(
                "To set up a subtitle project, call initialize_project with its directory and target language. ",
                "Use search_okf and validate_okf for the target language's OKF bundle. ",
                "Before you edit an existing subtitle, call prepare_subtitle to back up and register the file. ",
                "Check the current revision before each edit. Each edit saves the previous version. ",
                "Use inspect_ass and update_ass for script properties and global styles. To start a new ASS file, call create_ass. Add events with create_ass_events or insert_events_from_source. ",
                "Preserve styles, layers, timing, and tags unless the user requests changes. ",
                "Check ambiguous timing matches with diagnose_context. ",
                "Use collect_fonts with dry_run true for read-only coverage checks. Copy fonts only when requested. ",
                "Before delivery, compare the ASS file with a known baseline using audit_subtitle."
            ))
    }
}

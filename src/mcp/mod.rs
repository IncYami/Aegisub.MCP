use rmcp::{
    handler::server::wrapper::Parameters, model::CallToolResult, schemars, tool, tool_router,
};
use serde::{Deserialize, Serialize};

mod ass;
mod fonts;
mod okf;
mod project;
mod server;
mod subtitle;
mod timing;
mod typesetting;
mod video;
pub(crate) use server::SubtitleServer;
#[cfg(test)]
mod tests;

fn tool_error(message: impl Into<String>) -> CallToolResult {
    CallToolResult::structured_error(serde_json::json!({ "error": message.into() }))
}

fn tool_result<T: Serialize>(result: Result<T, crate::subtitle::SubtitleError>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(
            serde_json::to_value(value).expect("serializable tool response"),
        ),
        Err(error) => tool_error(error.to_string()),
    }
}

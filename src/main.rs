mod fonts;
mod mcp;
mod okf;
mod project;
mod subtitle;
mod timing;
mod typesetting;
mod video;

use rmcp::{ServiceExt, transport::stdio};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let service = mcp::SubtitleServer::default().serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}

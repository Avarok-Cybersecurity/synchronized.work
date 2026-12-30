//! What the server is to its client: its instructions, its tools, and that every tool call is the
//! agent's own sign of life. What the session's program renews by itself is not.

use rmcp::handler::server::tool::ToolCallContext;
use rmcp::model::{CallToolRequestParams, CallToolResponse, ServerCapabilities, ServerConfig};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData as McpError, tool_handler};

use super::{SwServer, channel, instructions};

#[tool_handler(router = self.tool_router)]
impl rmcp::handler::server::ServerHandler for SwServer {
    fn get_info(&self) -> ServerConfig {
        let mut capabilities = ServerCapabilities::builder().enable_tools().build();
        if self.channel {
            capabilities.experimental = Some(channel::experimental());
        }
        ServerConfig::new(capabilities).with_instructions(instructions::TEXT)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        // The daemon may be stopped; then the tool itself says so.
        if let Err(e) = self.name.acted(&self.cwd).await {
            eprintln!("sw-mcp serve: noting that this session is at work: {e}");
        }
        let call = ToolCallContext::new(self, request, context);
        self.tool_router.call(call).await
    }
}

//! studio-mcp 的入口：拉起 stdio MCP 服务器。
//!
//! 客户端配置形态（Claude Desktop / pi / 任何 MCP 宿主）：
//! 命令指向本二进制，agent 拉起它、经 stdio 说话。

use std::sync::{Arc, Mutex};

#[tokio::main]
async fn main() {
    let conn = studio_storage::open_default().unwrap_or_else(|e| {
        // 数据库打不开就没有可说的——原话进 stderr，MCP 客户端读得到。
        eprintln!("studio-mcp 启动失败：{e}");
        std::process::exit(1);
    });
    let tools = studio_mcp::StudioTools::new(Arc::new(Mutex::new(conn)));
    let (stdin, stdout) = rmcp::transport::stdio();
    rmcp::serve_server(tools, (stdin, stdout))
        .await
        .unwrap_or_else(|e| {
            eprintln!("studio-mcp 握手失败：{e}");
            std::process::exit(1);
        })
        .waiting()
        .await
        .ok();
}
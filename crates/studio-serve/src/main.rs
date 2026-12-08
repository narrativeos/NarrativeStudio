//! Binary: the sidecar's HTTP surface. Binds 127.0.0.1:4808 by default;
//! STUDIO_SIDECAR_PORT / STUDIO_SIDECAR_BIND override. Port 4808 is chosen
//! because 4801-4807 are already taken by LangFixer's own services (see that
//! repo's docs/OPERATIONS.md port table).
//!
//! 组装本身在 `studio_serve::server::run`——桌面端进程挂的是同一套路由
//! 与同一把数据库锁，这里的 main 只是「以独立进程跑它」的那一种宿主。

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("STUDIO_SIDECAR_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4808);
    let bind = std::env::var("STUDIO_SIDECAR_BIND").unwrap_or_else(|_| "127.0.0.1".to_string());

    // 命令面（Web 端的后端）：数据库可用就挂上，不可用就警告后继续当
    // 纯测量 sidecar——LangFixer 的集成不因它而断。桌面端开着时锁库，
    // 命令面挂不上属正常（用 STUDIO_DB_PATH 另开一个库）。
    let api_state = match studio_serve::api::open_state() {
        Ok(state) => {
            eprintln!("命令面已挂载（库：{}）", state.db_path.display());
            Some(state)
        }
        Err(e) => {
            eprintln!("命令面未挂载（仅测量 sidecar）：{e}");
            None
        }
    };

    if let Err(e) = studio_serve::server::run(&bind, port, api_state).await {
        eprintln!("studio sidecar server error: {e}");
        std::process::exit(1);
    }
}

#!/usr/bin/env bash
# 开发跑法：桌面端完整实例（Tauri 主进程 + vite 热更）。
# Web 面另开一个终端：cargo run -p studio-sidecar，vite 的 /api 代理
# 会把命令面转到 4808——不起 sidecar 也不碍事，解释页照旧。
set -euo pipefail
cd "$(dirname "$0")/../crates/studio-app"
pnpm tauri dev
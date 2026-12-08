#!/usr/bin/env bash
# studio-mcp 的 agent 入口：解析仓库根、按需构建、exec 二进制。
# MCP 客户端（pi / Claude Desktop / Orca）的 command 指向这里。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT/target/release/studio-mcp"

if [[ ! -x "$BIN" ]]; then
  echo "studio-mcp 未构建，先跑 cargo build --release -p studio-mcp…" >&2
  cargo build --release -p studio-mcp --manifest-path "$ROOT/Cargo.toml" >&2
fi

exec "$BIN"
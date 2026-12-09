#!/usr/bin/env bash
# NarrativeStudio 构建脚本：Rust workspace + Web 前端
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> cargo build (workspace)"
cargo build --workspace

echo "==> web: pnpm install"
cd crates/studio-app
pnpm install --frozen-lockfile

echo "==> web: pnpm test"
pnpm test

echo "==> web: vite build"
pnpm build

echo "==> 构建完成（dist 在 crates/studio-app/dist）"
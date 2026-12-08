#!/usr/bin/env bash
# scripts/release.sh — 一条链出三样：桌面安装包 + sidecar 二进制 + Docker 镜像。
# 三样同一版本号：Cargo.toml [workspace.package] version 是单一事实源。
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -A2 '\[workspace.package\]' Cargo.toml | grep '^version' | head -1 | sed 's/.*= *"\(.*\)"/\1/')
echo "==> 发布版本 v${VERSION}"

echo "==> 1/4 前端构建（Web 面 dist，镜像里要 COPY）"
cd crates/studio-app
pnpm install --frozen-lockfile
pnpm build
pnpm test
cd ../..

echo "==> 2/4 桌面安装包（tauri bundle：.app + .dmg / 安装包）"
cd crates/studio-app
pnpm tauri build
cd ../..

echo "==> 3/4 sidecar 二进制"
cargo build --release -p studio-sidecar

echo "==> 4/4 Docker 镜像"
docker build -f deploy/Dockerfile -t narrative-studio:"${VERSION}" .

echo "==> 发布完成（v${VERSION}）："
echo "    桌面：crates/studio-app/src-tauri/target/release/bundle/"
echo "    sidecar：target/release/studio-sidecar"
echo "    镜像：docker images narrative-studio:${VERSION}"
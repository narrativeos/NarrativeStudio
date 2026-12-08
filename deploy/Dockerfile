# studio-serve 的镜像：API 服务 + Web 面同一进程。
# 构建上下文为仓库根目录：`docker build -f deploy/Dockerfile .`
FROM rust:1-bookworm AS builder
WORKDIR /app
# duckdb（bundled）要编 C++：rust 镜像自带 g++，无需额外装包。
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release -p studio-sidecar

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/studio-sidecar /usr/local/bin/studio-sidecar
# Web 面：前端构建产物（仓库根目录先跑 scripts/build-web.sh 生成 dist）。
# 目录不存在时服务只当测量 sidecar + 空命令面跑，不炸。
COPY crates/studio-app/dist /app/web
ENV STUDIO_WEB_DIR=/app/web
# 数据落卷：单人本地服务一人一库；自部署挂 /data 即持久化。
ENV STUDIO_DB_PATH=/data/narrative_studio.duckdb
VOLUME /data
EXPOSE 4808
CMD ["studio-sidecar"]
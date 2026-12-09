# 运维手册

## 三种跑法

**桌面端（主形态，命令面内置）**：`scripts/dev.sh`（开发）或安装包。
桌面进程自己挂 4808（R0 共存）：浏览器打开 4808 就能用 Web 面，
桌面开着也一样。DuckDB 在
`~/Library/Application Support/com.narrativeos.studio/`（macOS）。

**API + Web 同进程（不开桌面）**：

```bash
cargo run -p studio-sidecar          # 本机：与桌面端同库，桌面开着会锁库降级
docker build -f deploy/Dockerfile . && docker run -p 4808:4808 -v studio-data:/data <image>
```

Web 面 = 同一进程的静态托管。部署前先在仓库根目录 `pnpm --dir crates/studio-app build` 生成 dist（镜像里已 COPY）。

**纯测量 sidecar**（LangFixer 集成）：上面任意跑法在数据库不可达时的降级形态，测量面永远可用。

## 三面联测清单（发版前过一遍）

同一项目同一库，三张面读到的必须是同一份：

1. 桌面端生成八维（或确认缓存已在）
2. 桌面开着 → 浏览器 4808 → 分析页显示同一批描述（同 model 同时间戳）
3. API 导出报告与桌面导出逐字节一致（`cmp` 两个 Markdown 文件）
4. 关掉桌面 → `cargo run -p studio-sidecar` → 同样的请求仍然通（同库）
5. 桌面重开 → 4808 恢复（共存挂载），无双重打开报错

## 端口与地址

| 面 | 默认 | 覆盖 |
|---|---|---|
| sidecar / API / Web | `127.0.0.1:4808` | `STUDIO_SIDECAR_PORT` / `STUDIO_SIDECAR_BIND` |
| vite 开发服务器 | `127.0.0.1:1422`（`/api` 代理到 4808） | `crates/studio-app/vite.config.ts` |
| LangFixer 侧占用 | 4801–4807 已占 | 选 4808 的原因 |

## 健康检查

`curl -s localhost:4808/healthz` → 契约版本 + 能力清单。命令面是否挂载
看启动日志：「命令面已挂载（库：…）」或「命令面未挂载（仅测量 sidecar）：…」。

## 常见故障

| 症状 | 原因 | 处置 |
|---|---|---|
| 命令面未挂载 | 桌面端开着锁库 / 库文件损坏 | 关桌面端，或 `STUDIO_DB_PATH` 指到独立库 |
| AI 任务全 error | 端点不可达 / 未配置 | 错误原话点名缺什么；设置页或 `POST /api/llm/config` |
| AI 任务慢、单任务 60s 超时 | 推理模型 thinking 太重 | 换非推理模型；重试即缓存感知补漏，已落地维度不重复出网 |
| Web 面打开是解释页 | sidecar 没起 | 起 sidecar 或检查 `STUDIO_WEB_DIR` |
| 导出 PDF 失败 | 系统缺 CJK 字体 | 装 PingFang / Noto CJK 任一（fontdb 扫描） |

## 缓存与重试语义（两面同一条）

- 统计分析与 AI 八维都按 `(project_id, dimension, input_hash)` 缓存；
  `input_hash` 是内容的 SHA-256，改一个字才 miss。
- `error` 裁决**不落库**——世界的暂时状态，下次自然重试；`ok`/`skipped`
  落库，`force` 才重写。
- 对比页/对比报告**绝不出网**：只读缓存，没生成过印「未生成」。
## 键盘走查（Web 面发版前过一遍）

不带鼠标把三张页面走通，每一步焦点都该有看得见的去处：

1. **首页**：第一个 Tab 落在「跳到主内容」，回车焦点进 `<main>`；
   继续 Tab 到项目行，Enter 打开分析页。
2. **分析页**：维度导航 Tab 可达且带 `aria-current`；图表的
   `aria-label` 在 VoiceOver 里读得出内容；AI 面板未生成时，
   「运行 AI 分析」按钮可达。
3. **设置页**：Tab 依次经过端点 → 模型名 → 密钥 → 保存；把端点清空
   再保存，错误出现在字段下方且 VoiceOver 读出「端点不能为空」。
4. **删除确认**：侧栏行尾垃圾桶 Tab 可达（悬停/聚焦才显形）；Enter
   打开 Dialog，焦点落在「取消」；Tab 在弹窗内回卷；Esc 关闭后焦点
   回到原来那个垃圾桶。
5. **对比页**：项目行复选 Tab 可勾，勾满两个后「进入对比」可达。

任何一步焦点消失、或 Tab 走进弹窗出不来，都算发版阻断。

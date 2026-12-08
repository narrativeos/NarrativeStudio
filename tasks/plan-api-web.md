# Plan 5：架构对齐 LangFixer——一个引擎，三张面

参照 `/Users/futuremeng/github/narrativeos/LangFixer` 的项目形态做架构调整与补全。

## 差距诊断

LangFixer 形态：`shared-model` 等 8 个纯引擎 crate + `api-server`（Axum，40+ 端点，
Docker 化）+ `desktop-app`（Tauri 2 离线）+ `web-ui`（浏览器）——**三张面共享同一套
核心引擎**，配 `scripts/`（build/dev）与 `docs/API.md` / `OPERATIONS.md`。

NarrativeStudio 现状与差距：

| 面 | 现状 | 差距 |
|---|---|---|
| 引擎 | studio-core / import / analysis / storage / report 五 crate 纯函数 | ✅ 已齐 |
| 桌面 | studio-app（Tauri 2 + React） | ✅ 已有 |
| API | studio-serve 仅 4 条路由（/healthz /reference /metrics /diff-report），是 LangFixer 调它的测量 sidecar | ❌ 不是完整 API 面 |
| Web | 前端可在浏览器打开，但 bridge 只判 "tauri"/"none"，无数据通路 | ❌ 无 Web 面 |
| 编排 | analyze/ai/report 的编排锁在 `studio-app/src-tauri`（pub(crate)），API 面够不着 | ❌ 不可共享 |
| 部署 | 无 Dockerfile、无 build/dev 脚本（仅 3 个杂项脚本） | ❌ 缺 |
| 文档 | development.md / product-design.md | 缺 API.md / OPERATIONS.md |

## 目标形态

```
NarrativeStudio/
├── crates/
│   ├── studio-core / studio-import / studio-analysis / studio-storage / studio-report   # 引擎（已有）
│   ├── studio-llm/          # 新增：OpenAI 兼容客户端（搬 studio-app 的 llm.rs；对齐 LangFixer 的 langfixer-llm）
│   ├── studio-pipeline/     # 新增：编排共享层——ProjectAnalysis 全流程 + AI 八维 + 报告/对比缓存读
│   ├── studio-serve/        # 升级：sidecar 4 路由保留 + /api 完整命令面（Web 面的后端）
│   └── studio-app/          # 桌面端：命令面变薄壳，只留 Tauri 事件/文件对话框等本地职责
├── Dockerfile               # 新增：API 服务镜像（对齐 LangFixer deploy 形态）
├── scripts/build.sh dev.sh  # 新增
└── docs/API.md OPERATIONS.md # 新增
```

**一个决策先说清**：LangFixer 的 Web 面是另一个 Vue 工程（web-ui/）。NarrativeStudio
**不复制这个做法**——React 前端的 `bridge.ts` 本来就是为双通路设计的（桌面走 Tauri IPC，
浏览器走 HTTP），补一个 "http" 桥型即可复用同一个前端，不养第二套 UI。这是有意的偏差。

## 切片（每片编译 + 测试绿 + 独立提交）

- [x] Task S1: 本计划
- [x] Task S2: `studio-llm` crate——llm.rs 整体搬家（依赖只有 storage + reqwest，
  干净）；studio-app 以 `pub use studio_llm as llm` 保持 `crate::llm::` 调用点不动
- [x] Task S3: `studio-pipeline` crate——编排搬家：
  - 统计侧：`ProjectAnalysis` / `analyze_project` / `load_project_document` /
    `persist_analysis` / `cached_analysis`（从 commands/analyze.rs）
  - AI 侧：`AiTask` / `AiAnalysis` / 八维规格与缓存 / 并行任务核心（从 commands/ai.rs，
    事件发射改为回调参数——桌面传事件版，API 传 no-op）
  - 报告侧：报告 Markdown 生成 + 对比 Markdown（从 commands/report.rs 的缓存读部分）
  - studio-app 命令改薄壳：签名与行为不变，纯委托
- [x] Task S4: `studio-serve` 升 API 服务——/api 命令面（JSON in/out）：
  projects 列表/删除、analyze（带 force）、ai get/run（tier+force）、llm config 读写、
  report 生成、compare 生成；既有 4 条 sidecar 路由不动；集成测试打真库
- [x] Task S5: Web 面——`bridge.ts` 增 "http" 桥型（探测 API 可达）；transport 把
  invoke(cmd, args) 映射到 REST；`pnpm dev` 走 vite 代理；studio-serve 挂 dist 静态目录
- [x] Task S6: 部署与文档——Dockerfile、scripts/build.sh + dev.sh、
  docs/API.md + OPERATIONS.md、development.md 架构图更新

## 不做（记录理由）

- **Web 面第二套前端**：bridge 已备好，复用 React 一套，见上面偏差说明
- **导入上云**：浏览器传文件（multipart 导入）留到 Web 面验收后另议——S4 先做
  查询/分析/报告面，导入仍走桌面端
- **MCP server**：LangFixer 也没有；要做得另开计划
- **鉴权/多用户**：LangFixer api-server 有 auth；NarrativeStudio 是单机单人形态，
  绑 127.0.0.1 或内网自部署即可，S4 不做账号
## 收口记录（2026-12-08）

- S2 `52ef8aa`：studio-llm 搬家
- S3 `638d597` + S4a `fd9428e`：studio-pipeline 中枢（含报告侧共享层）
- S4b `93ff8df`：/api 命令面八路由 + 集成测试
- S5 `6599606`：双桥型（http 运输 + 静态托管 + vite 代理）
- S6：Dockerfile + scripts + docs/API.md + OPERATIONS.md（本提交）

计划外收益：修掉一个真 bug——报告侧 ai_report_tasks 原来只送三个 Quick
维度进 Markdown，Deep 五维在单项目报告里永远印「未生成」；S4a 顺带补齐八维。

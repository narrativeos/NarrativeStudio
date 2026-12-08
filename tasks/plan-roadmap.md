# 总路线：把散落的欠账排成一条线

前面几轮讨论里挂账未做的事项，加 plan-ui 的五个切片，排成一份总计划。
原则不变：**有测试门才提交，有验收标准才收口**。

## 欠账清单（出处）

| 欠账 | 出处 | 量级 |
|---|---|---|
| Deep 真实 token 测量，回填 §6.5.4 的 ~15K/~50K 预估 | Plan 4 收口时的可选跟进 | 半天 |
| Web 面从没在真浏览器里跑过全流程 | Plan 5 S5 只立了桥，没验收 | 1 天 |
| 导入上云：浏览器传文件（multipart） | Plan 5「不做」清单，留到 Web 面验收后 | 1 天 |
| 保存/导出在 Web 面没接线（write_text_file 等点名报「用桌面端」） | Plan 5 S5 的映射表 | 并入 R2 |
| MCP server：把读与分析面暴露给 agent | 架构盘点时讨论过两次 | 1 天 |
| UI 五切片（路由/无头组件/表单/a11y/Web 体验） | plan-ui.md | 2.5 天 |
| CI 只测 Rust+前端单测，sidecar 与 Docker 不在门里 | Plan 5 S6 之后 | 半天 |

## 切片（依赖序）

### R1: Deep token 实测回填（半天，独立先行）
- [ ] `studio-llm` 的 `chat_completion` 把响应里的 `usage`（prompt/completion
  tokens）带出来——现在读了响应体却扔掉了用量
- [ ] 真端点跑一次 Quick 3 任务 + Deep 8 任务（72 万字合稿），记实测值
- [ ] 回填 `docs/product-design.md` §6.5.4 的预估列：预估改实测，
  标注测量日与模型；预估与实测偏差大就改文案不是改数字掩盖

**验收**：§6.5.4 表格里没有「~」开头的 token 数。

### R2: Web 面真浏览器验收 + 保存接线（1 天，依赖 R1 无）
- [ ] 真浏览器（devtools/浏览器工具）走全链路：起 sidecar → 打开 4808 →
  读列表 → 分析（force 重算）→ AI 生成（Quick/Deep）→ 生成报告 →
  两书对比 → 设置读写 → 删除确认
- [ ] 报错路径：未配置端点、假端点、坏 id、服务器中途掉线——原话上屏
- [ ] 保存接线：报告/对比 Markdown 走浏览器下载（Blob + `<a download>`），
  不再点名「用桌面端」；PDF/HTML 导出同样接下载
- [ ] 发现即修：验收清单里每条过不了就是 bug，不当「以后再说」

**验收**：清单全绿 + 修复各自的测试。

### R3: MCP server（1 天，依赖 R2 无——pipeline 中枢已就位）
- [ ] 新 crate `studio-mcp`：`rmcp`（官方 Rust MCP SDK）+ stdio transport
- [ ] 工具面 = 读与分析那半：`list_projects` / `analyze_project` /
  `get_ai_analysis` / `run_ai_analysis` / `compare` / `report_markdown`；
  底下是同一个 `studio-pipeline`，同库同哈希
- [ ] 不做：导入、文件保存（agent 要的是读，不是写盘）
- [ ] 挂进 agent 生态：配置进仓库的 MCP 设置样例，Orca/Claude 可用

**验收**：agent 里 `list_projects` 报出真库项目；`analyze_project` 返回
与桌面端一致的数字；无端点时 `run_ai_analysis` 的 skipped 原因如实上屏。

### R4: 导入上云（1 天，依赖 R2——浏览器链路先验过）
- [ ] `POST /api/projects` multipart：文件字节 + 项目名，服务端走
  `studio-import` 同一解析，spawn_blocking，进度轮询（HTTP 无事件桥）
- [ ] Home 页文件选择 + 上传态；成功后列表刷新
- [ ] 编码探测沿用 `encoding_rs` 那条路（GB18030/GBK/GB2312）

**验收**：浏览器里把真书稿传上去，分析与桌面端导入同一项目逐字节一致。

### R5: UI 五切片（2.5 天）——见 plan-ui.md，原文照跑
- U1 路由 → U2 无头组件（Dialog 先行）→ U3 设置页表单 →
  U4 a11y 基线 → U5 Web 体验补全（U5 依赖 R2 的验收结论）

### R6: CI 门补全（半天，随 R2 顺路）
- [ ] `.github/workflows/ci.yml` 加：`cargo test -p studio-serve` 的
  集成测试与 `cargo build --release -p studio-sidecar` 冒烟
- [ ] Docker 镜像构建进 CI（或每周一次的 schedule build，视 runner 时长）
- [ ] `scripts/build.sh` 作为发布门的唯一入口，CI 调它

## 顺序与总量

**R0 → R1 → R2 → R3 → R4 → R5 → R6**，总计 ~7.5 天。

R0 先行——R2 的 Web 验收在「桌面开着也能连」之后验才有意义；R1 最小可
插队（半天见效）；R3 与 R2/R4 无依赖，agent 集成急着可以提序；R5 的 U5
与 R6 压轴。

## 不做（汇总，防手痒）

- 组件库、状态库、SSR（plan-ui.md 已记）
- 第二套前端（plan-api-web.md 已记）
- MCP 的文件写入类工具（R3 内记）
- 多用户/鉴权（Plan 5 已记：单人本地 + 内网自部署形态不变）
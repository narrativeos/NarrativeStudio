# TODO: 作者声音 LLM 半边 · Quick 档 3 任务（明细与验收见 plan.md）

已拍板：密钥存 DuckDB settings；Quick = voice + 弧线 + 主题；双书对比并排展示 AI 文风描述（只读缓存）。

## Phase 1: Foundation
- [x] Task 1: LLM 客户端与配置（studio-app：llm.rs + DuckDB settings + get/set_llm_config，密钥打码）
- [x] Task 2: voice 文风 prompt 构建器（studio-analysis：ai_prompts.rs 纯函数 + 快照测试）
- [x] Task 3: arc / theme prompt 构建器（复用骨架；readable/source 门与统计侧同源；章节摘要由 builder 从 doc 内部派生）

- [x] Checkpoint: Foundation
- [x] cargo test 通过（workspace 449 绿）；mock 端点跑通；三个 prompt 快照稳定

## Phase 2: 接线
- [x] Task 4: AI 半边后端接线（commands/ai.rs：run_ai_analysis / get_ai_analysis；voice-ai/arc-ai/theme-ai 三缓存维度；三任务 tokio::join! 并行 + ai-progress；失败不缓存不阻塞；analyze_project 保持不动以保默认档逐字节一致——偏差：Quick 档由独立命令触发而非 analyze_project 的 llm_tier 参数）
- [x] Task 5: UI 设置页 + 作者声音 AI 面板（偏差：AI 字段不进 ProjectAnalysis/analysis-shape，而是独立的 AiAnalysis 结构由 get_ai_analysis/run_ai_analysis 返回；缓存缺失时面板保持「未生成」）
- [x] Task 6: UI 弧线 / 主题面板的 AI 标注区（含 skipped 原因与章节锚点跳转；引用名取自 t1.sections 的章节路径，落空时回到本节锚点）

## Checkpoint: Core Features
- [x] 默认档逐字节一致（golden/integration 绿）；AI 档三任务端到端；单任务失败只影响自己

## Phase 3: 对比、导出与文档
- [x] Task 7: 双书对比并排 AI 文风描述（只读缓存，绝不为对比出网；未生成显示「未生成」；导出走 compare_report_generate 同一缓存读路径，报告 Markdown 新增「AI 文风描述（AI 生成，非测量）」一节，知识球导出不含）
- [x] Task 8: 报告导出带 AI 章节（report_generate 只读缓存读三 verdict 追加「AI 描述（AI 生成，非测量）」一节；error 不打印错误内容只写「未生成」；空缓存一节整体缺失、golden 逐字节不变；HTML/PDF 从已入库 Markdown 排版自动跟随；知识球导出不含。新增 studio-report 3 个测试 + lib.rs 导出 AiTaskReport + ai.rs 抽出 cached_ai_bundle）
- [x] Task 9: 文档同步（development.md §2 环境变量注/§4.1 命令表新增 get/set_llm_config+run/get_ai_analysis/§6.2 LLM 通道落点/§6.5 AI 缓存维度与 t2-ai tier/§6.6 AI 一节/§9.4 排障行/架构图 T2 行；product-design.md §6.5.2 实现状态注/§6.5.4 并行偏差注/M4 LLM 条目改已实现；studio-core LlmTier 注释标明 Quick 由 run_ai_analysis 触发而非 llm_tier 参数）

## Checkpoint: Complete
- [x] 全部验收标准满足，交人评审（lint/typecheck/前后端测试全绿，2026-12 提交）

## Phase 4（已排上，明细见 plan-phase4.md）

先做 A（小，纯前端），B 的并发/触发两拍板后再动。

### A: 对比页并排弧线 / 主题 AI ✅ 已收口
- [x] Task A2: Compare.tsx 三区并排 AI 描述（AiCompareSection 同款口径，skipped 带原因）
- [x] Task A3: 导出同步（CompareProject 增 arc_ai/theme_ai + Markdown 三节 + 新测试；write_ai_section 三次独立调用避开闭包异型）

### B: Deep 档 8 任务（剩 5：角色弧线 / 冲突 / 情节线 / 建议 / 关注点）✅ 已收口
- [x] 拍板 2: Deep 并发策略——跟 Quick 并行（已落文档，§6.5.4 串行约束改写）
- [x] 拍板 3: 触发方式——`run_ai_analysis` 加 `tier` 参数（quick 默认 / deep）
- [x] Task B1: 5 个 prompt 构建器 + 9 个新测试（门与统计侧同源门；截断上限 12/8/12/12）
- [x] Task B2: Deep 接线——五新维度（char/conflict/plot/advice/concerns-ai）；
  Quick/Deep 统一走 JoinSet 并行（顺带把三任务 tokio::join! 换成同一套代码）；
  bundle 八字段，旧缓存缺五字段不算坏形状
- [x] Task B3: UI——五个新 AiPanel（角色/冲突/情节线/建议/关注点）；
  偏差：未加全局开关，Deep 由五个新面板的生成按钮触发（一点即八任务，
  Quick 三任务命中缓存复用）；分析页三 Quick 面板不变
- [x] Task B4: 对比页 / 导出带 Deep 维度（八维全并排 + 导出五节 + 新测试）
- [x] Task B5: 文档同步（development 命令表/缓存维度/架构图 + product-design
  §6.5.2 实现状态/§6.5.4 并发表述/M4 补 Deep 条目 + studio-core LlmTier 注释）

---

## Plan 5：架构对齐 LangFixer（plan-api-web.md）

一个引擎三张面：桌面（已有）+ API 服务 + Web 面。S2 studio-llm → S3 studio-pipeline →
S4 /api 命令面 → S5 http 桥型 → S6 部署与文档。逐片提交，每片全绿。

### 收口 ✅
- [x] S2 studio-llm / S3 studio-pipeline / S4 /api 命令面 / S5 双桥型 / S6 部署与文档
- 计划外修复：单项目报告的 AI 节原来只有 Quick 三维——补成八维

---

## Plan UI：路由 → 无头组件 → 无障碍（plan-ui.md）

前置判断已与用户对齐：组件库永不进，只引路由与无头组件。
U1 路由（hash，手写，深链接）→ U2 Radix 按需（Dialog 先行）→
U3 设置页表单 → U4 a11y 基线 → U5 Web 体验补全。总计 ~2.5 天。

---

## 420 对口型双轨选型（设计稿已立：420-design.md）

420 对口型 双轨评估——A 真人照片/视频系、B 2D/3D 数字化系。
设计稿落 `tasks/420-design.md`（420 分支 feat-lip-sync-video），三节立账：

- 设计稿 ① channel 接口位：口型通道请求收口 8405 编排层第 6 接口位（帧调度），realtime 档出可选 lipsync 帧字段、offline 档出整段时间线；lipsync-contract@1 进 SidecarRegistry 契约枚举
- 设计稿 ② 形象注册：能力行 `voice.lipsync.<engine>:on-demand` 进 100 画像侧车档；形象注册表（track/assets/capabilities/license/status）+ NarrativeStudio 侧形象↔PERSON 实体绑定（ent:<16hex> 经 knowsphere metadata 携带）
- 设计稿 ③ 延迟账：显存预算/推理延迟/端到端帧延迟/降级路径 四栏 × B realtime/B offline/A realtime/A offline 四行；B realtime 显存账 2–4 GiB → MB 级
- 判据核验：B 肢体同步扩展（骨骼重定向 + 已登记 BlazePose 感知侧车）与实时性（CPU 参数帧 vs GPU 扩散渲染）**两条件均成立 → 弃 A 为主轨**，A 转 historical 对照行登记
- [ ] 落地验收四条见 420-design.md 尾节；B realtime 两数已实测回填（459，2026-12-30：541 fps 持续 / 首帧 114 ms 冷 7 ms 热 / 逐帧 p50 1.54 ms，结论「可弃 A」成立；A 对照 MuseTalk 17.8 fps / 440 ms / 7 GB 显存，三维度全输）——见 420-design.md ③.1 实测回填

## 总路线（plan-roadmap.md）——把散落欠账排成一条线

R1 Deep token 实测回填（半天）→ R2 Web 面真浏览器验收 + 保存接线（1 天）→
R3 MCP server（1 天，rmcp + studio-pipeline）→ R4 导入上云 multipart（1 天）→
R5 UI 五切片照 plan-ui.md 跑（2.5 天）→ R6 CI 门补全（半天）。总计 ~6 天。

总路线插队修正：**R0 三面收口先行**——命令面挂进桌面进程（共存）、
发布件一条链、三面联测，~1.5 天，总计改 ~7.5 天（见 plan-roadmap.md）。

R0 三面收口 ✅（bbb652b 共存挂载 + 实机验收 + release.sh 发布链 + 联测清单进 OPERATIONS）

R1 Deep token 实测 ✅（usage 进缓存 + 9.2K/29K 回填 §6.5.4，预估改实测）

R2 Web 面验收 ✅（真浏览器 Orca 八项全绿：列表/分析/AI/报告/对比/导出 md+pdf/设置回填；/api/render 路由 + 浏览器下载桥）

fix(storage) 缓存写入改 upsert ✅（真库踩中 DuckDB 唯一索引删除失败；主键改写路径绕开，32 项存储测试绿）
R3 MCP server ✅（studio-mcp crate + 六工具 + stdio 真库验收 + .mcp.json 样例 + docs/MCP.md）

R4 导入上云 ✅（multipart 路由 + pipeline 导入相位 + Home Web 分支；真浏览器 741KB 书稿上传→分析渲染验收）

U1 路由 ✅（lib/router.ts 手写 hash 路由 + 9 项测试；深链接/刷新保持/前进后退/勾选进 URL 真浏览器验收）

## U5 Web 体验补全（收口 2026-12-09）
- lib/online.ts 广播站 + 4 测：桥深处只广播「通不通」，怎么说一次是界面的事；状态没变不广播（轮询 5 秒不该抖 React）
- lib/title.ts documentTitle 纯函数 + 4 测：读不到名字退回基名，不猜
- App.tsx：探测期骨架（解释页不再一闪）、离线常驻横幅 + 5 秒重连轮询（戳通自动恢复并读回列表）、标题跟随路由
- 真浏览器验收：项目页标题点名书稿 ✓；拔服务点项目 → 横幅响 ✓；重启 → 横幅退、页面在 ✓
- 18 文件 / 220 测绿；U1–U5 全数收口，plan-ui 完卷

## R6 CI 门补全（收口 2026-12-09）
- ci.yml：rust 门尾补 sidecar 冒烟（真端口 4899 + healthz + 命令面）——oneshot 测路由表，冒烟测「服务真站得起来」；本地预演 ok=1
- ci.yml：docker 镜像门（每周 UTC 03:00 / 手动 dispatch），构建后容器里 healthz 真答一次；js-yaml 校验通过
- scripts/build.sh 补 pnpm test——发布门不放没测过的 dist 出去
- scripts/release.sh 1/4 收编 build.sh——CI 与人按同一个按钮
- 4 门齐整：rust / frontend / package(manual→release.sh) / docker(weekly)

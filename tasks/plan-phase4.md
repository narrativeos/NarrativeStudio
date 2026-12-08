# Implementation Plan: Phase 4（对比页弧线/主题 AI + Deep 档 8 任务）

承接 plan.md（作者声音 LLM 半边，已收口）的两个候选项，先做小的 A。
铁律不变：AI 文本是**描述**不是测量——不进评分、不进清单、口径标注
「AI 生成，非测量」；缓存只读，绝不为对比出网；单任务失败不拖别人。

## 已拍板 / 待拍板

1. **已拍板（A）**：对比页弧线/主题 AI 用与文风描述同款并排口径（AiCompareSection 区块、只读缓存、未生成/失败照实显示、skipped 带原因）。导出同步是 A3，**可砍**——砍掉时对比页与导出不一致处注明。
2. **待拍板（B1）**：L2 并发策略。设计文档（product-design §6.5.4）说 Deep 串行限流，Quick 并行已是既成偏差先例——建议 Deep 也并行（8 个独立任务、各自 tagged，串行只会把 ~20s 堆成 ~160s）。
3. **待拍板（B2）**：触发方式。建议扩展现有 `run_ai_analysis` 加档位参数（`quick | deep`），Deep 跑全部 8 任务（含 3 个 Quick 的缓存复用），不开新命令——前端只有一个 AI 开关语义。

## A: 对比页并排弧线 / 主题 AI（先做，纯前端 + 可选导出）

**现状**：对比页 effect 已经在调 `get_ai_analysis` 拿整个 `AiAnalysis` bundle
（只读缓存），只是取了 `voice_ai` 一个字段——后端无需改动。

- [x] Task A2: Compare.tsx——bundle 整份入 state；抽出本地 `AiCompareSection`
  区块组件；文风/弧线/主题三区并排（同款卡片、同「AI 生成，非测量」标注、
  同页脚口径）；skipped 态显示原因（如「纯文本导入，弧线线读不到」），
  三态与分析页 AiPanel 一致
- [x] Task A3: 导出同步——`CompareProject` 增 `arc_ai` / `theme_ai` 两个
  Option 字段；`compare_report_generate` 每书一次 `cached_ai_bundle` 带出
  三个 verdict；compare Markdown 增三节（`write_ai_section` 泛化助手）；
  新增并排测试；知识球不含；顺手删掉失去调用方的 `cached_voice_text`

**Verification:** 手动两书全有 / 一本 skipped / 一本未生成三态；导出（若做）
Markdown 与页面一致。

## B: Deep 档 8 任务（剩余 5 个）

§6.5.2 表格 8 任务中叙事弧线 / 主题 / 作者声音已落地，剩：**角色弧线、
冲突分析、情节线提取、关键建议、关注点生成**。

- [ ] Task B1: 5 个 prompt 构建器（studio-analysis，纯函数 + 快照测试）。
  输入全部取自既有 Stats 结构体不重算；门与统计侧同源：
  - 角色弧线：PERSON 实体 + 相关段落；无实体 → `None` 带 reason
  - 冲突：冲突相关段落（conflict.rs 已有定位）
  - 情节线：实体关系 + 章节内容（plot.rs）
  - 关键建议：T0/T1 结果摘要（assessment 维度 + checklist 摘要）
  - 关注点：异常检测结果（checklist / explicit / cliche 命中）
- [ ] Task B2: Deep 接线——5 个新缓存维度（`char-ai` / `conflict-ai` /
  `plot-ai` / `advice-ai` / `concerns-ai`，score NULL、prompt_version 入
  payload）+ 复用 3 个 Quick 维度；按拍板 2/3 决定并发与触发；8 任务各自
  tagged，`ai-progress` 事件沿用
- [ ] Task B3: UI——分析页 AI 开关升级「AI 分析（Deep，8 项）」；5 个新
  AiPanel 落在对应 Section（角色 / 冲突 / 情节 / 建议 / 关注点）；
  `*_ai` 新字段照旧当可选
- [ ] Task B4（候选，不阻塞）: 对比页 / 导出带 Deep 维度
- [ ] Task B5: 文档同步（§6.5.2 状态注、§6.5.4 L2 并发表述核对、
  development.md 命令与缓存维度表）

**Verification:** golden 逐字节不变；Deep 一次 8 任务全 tagged 落缓存；
断掉任一任务的输入源只影响它自己。

## Risks

| Risk | 缓解 |
|------|------|
| Deep 8 任务 prompt 总量 ~22K tokens，逼近 §6.5.4 的 ~50K 预算 | 各 builder 截断纪律照 Quick 的定段规则；实测 token 后回填文档 |
| 5 个新维度的缓存键与旧库兼容 | 照 §6.5 惯例：新维度行天然 miss，不动 ANALYSIS_VERSION |
| 对比页三区并排后页面过长 | 三区各一 section 沿用现有信息密度；不做折叠（AI 文本是读者要看的东西） |
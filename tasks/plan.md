# Implementation Plan: 作者声音 LLM 半边（T2 档 Quick：文风/弧线/主题）

> 完卷追记（2026-12-09 批量翻checkbox）：本计划全部落地于 Phase 4 之前
> 的提交链（Quick 三任务 / 对比只读缓存 / 报告 AI 章节），checkbox 是
> 后来补翻的。

## Overview

把 `LlmTier` 从合约接到实现：`analyze_project` 增加可选 LLM 档，`Quick` = 恰好 3 个任务——**作者声音文风描述、叙事弧线识别、主题提取**（与 `studio-core` 里 `LlmTier::Quick` 注释「3 LLM tasks」一致），各自产出 AI 描述，进缓存、UI、对比页与报告。铁律不变：AI 文本是**描述**不是测量——不参与评分、不进清单、UI/报告上与统计口径明确分开；LLM 失败不阻塞统计结果。

## 已拍板决定（2026-11-29）

1. **端点与密钥存 DuckDB settings 表**（不引 stronghold），经 Tauri command 读写；密钥不落日志、报告与错误信息。
2. **Quick 档纳入 3 个任务**：voice（文风描述）、arc（叙事弧线）、theme（主题提取）。Deep 档（8 任务）留在合约里不实现。
3. **双书对比并排展示两本书的 AI 文风描述**；对比走 `analyze_projects` 既有「始终读缓存」口径，**绝不为对比出网**，未生成的书显示「未生成」。

## Architecture Decisions

- **HTTP 客户端放 `studio-app/src-tauri`**：`studio-analysis` 保持纯函数（无网络、无 LLM），只新增 prompt 构建器；网络调用在 command 层。workspace 需新增 reqwest（仅 studio-app，不进 analysis/import）。
- **Prompt 构建在 studio-analysis**：每个任务一个纯函数，输入相同 → 输出逐字符相同（快照测试）；`prompt_version` 进缓存 payload。
  - voice：七组统计摘要 + 首/中/尾定段样本（每段截断规则固定）
  - arc：章节摘要 + 结构树（来自 structure/plot 已有数字，~2K tokens）
  - theme：Top-50 名词信号 + 章节摘要（复用 theme.rs 的词表与 source 口径；`source: "none"` 时**不出题**，与统计侧「读不到不猜」一致）
- **三个新缓存维度** `D_VOICE_AI / D_ARC_AI / D_THEME_AI`：payload 统一 `{ text, model, prompt_version, generated_at, status }`，`score` 恒 NULL。按 §6.5 惯例新增维度行天然 miss、不动 `ANALYSIS_VERSION`。命中即复用，仅 `force: true` 重新出网。
- **失败路径**：每个任务独立 tagged（`ok | error(message) | skipped(reason)`），一个失败不影响其余与统计主流程；`StudioError::Llm` 已存在。
- **三任务并行**：一次 `Promise.all`/`spawn` 式并发发出，压住 ~20s 总延迟；沿用 import-progress 模式发 `ai-progress` 事件。

## Task List

### Phase 1: Foundation（高风险项先做）

- [x] Task 1: LLM 客户端与配置（studio-app，DuckDB settings）
- [x] Task 2: voice 文风 prompt 构建器（studio-analysis，纯函数）
- [x] Task 3: arc / theme prompt 构建器（复用 Task 2 骨架）

### Checkpoint: Foundation
- [x] `cargo test` 通过；mock 端点跑通一次 chat completion；三个 prompt 快照测试稳定

### Phase 2: 接线

- [x] Task 4: analyze_project 接 LlmTier::Quick（3 任务并行 + 三缓存维度 + 失败不阻塞）
- [x] Task 5: UI —— 设置页 + 作者声音面板 AI 区
- [x] Task 6: UI —— 弧线 / 主题面板的 AI 标注区

### Checkpoint: Core Features
- [x] 默认档结果与今天逐字节一致（compare_check 守门）；AI 档三任务端到端；断网/坏 key 时统计区不受影响

### Phase 3: 对比、导出与文档

- [x] Task 7: 双书对比并排 AI 文风描述（只读缓存）
- [x] Task 8: 报告导出带 AI 章节（Markdown→HTML/PDF 自动跟随；知识球不含）
- [x] Task 9: 文档同步（development.md §6.x 口径 + product-design.md §6.5.2/M4 + studio-core 注释核对）

### Checkpoint: Complete
- [x] 全部验收标准满足，可供人评审

## 任务明细

### Task 1: LLM 客户端与配置（studio-app）

**Description:** 把配置的端点发一次 chat completion 并拿到文本；端点/模型/密钥有处可存。

**Acceptance criteria:**
- `src-tauri/src/llm.rs`：reqwest 最小 chat 客户端（URL/model/API key/timeout ≤60s），错误映射到 `StudioError::Llm`
- DuckDB settings 表存配置；Tauri command `get_llm_config` / `set_llm_config`；`get` 返回时对 key 打码
- 密钥不出现在任何日志、报告与错误信息里

**Verification:**
- [x] `cargo test -p studio-app`（本地 mock server 一次请求-响应）
- [x] 手动：假端点报错路径返回可读 Llm 错误

**Dependencies:** None | **Files:** `crates/studio-app/src-tauri/src/llm.rs`(新)、`src-tauri/src/commands/*`、`crates/studio-storage/src/*`、`Cargo.toml` | **Scope:** M

### Task 2: voice 文风 prompt 构建器（studio-analysis）

**Acceptance criteria:**
- `pub fn voice_ai_prompt(stats: &VoiceStats, doc: &SemanticDocument) -> Option<String>`：七组统计摘要 + 首/中/尾定段样本（各段截断字数固定），要求「只描述写法、不评价好坏、不提题材」
- 输入相同 → 输出逐字符相同（快照测试）；不足 600 字返回 `None`（与 `MIN_CHARS_FOR_FINDINGS` 同一口径）

**Verification:**
- [x] `cargo test -p studio-analysis`（快照 + 过短用例）

**Dependencies:** None | **Files:** `crates/studio-analysis/src/ai_prompts.rs`(新)、`src/lib.rs` | **Scope:** S

### Task 3: arc / theme prompt 构建器（studio-analysis）

**Description:** 另两个 Quick 任务的 prompt，复用 Task 2 的骨架与截断纪律。

**Acceptance criteria:**
- `arc_ai_prompt(&StructureStats, &PlotStats, chapter_summaries) -> Option<String>`：章节摘要 + 结构树；弧线线读不到（纯文本导入 `readable = false`）时 `None` 并带 reason
- `theme_ai_prompt(&ThemeStats, chapter_summaries) -> Option<String>`：Top-50 名词信号 + 章节摘要；词表 `source: "none"` 时 `None`，不猜
- 均快照测试；输出要求含「引用证据用章节名」以便 UI 跳转

**Verification:**
- [x] `cargo test -p studio-analysis`

**Dependencies:** 2 | **Files:** `crates/studio-analysis/src/ai_prompts.rs` | **Scope:** M

### Task 4: analyze_project 接 LlmTier::Quick

**Acceptance criteria:**
- 读 `AnalysisOptions.llm_tier`：`None` 时行为与现在逐字节一致；`Quick` 时三任务**并行**调用 Task 1 客户端 + Task 2/3 prompt，产出三个 tagged payload
- 缓存维度 `voice-ai / arc-ai / theme-ai`（score NULL）；命中即复用、`force` 才重跑；`prompt_version`/model 入 payload
- 后台执行 + `ai-progress` 事件，不锁 UI；单任务失败只影响自己

**Verification:**
- [x] `compare_check` 不带 flag 输出与 main 逐位一致
- [x] 手动：真端点跑一次，二次 analyze 命中缓存不再出网；只让 theme 任务失败，另两个正常

**Dependencies:** 1, 2, 3 | **Files:** `src-tauri/src/commands/analyze.rs`、`crates/studio-storage/src/*`、`crates/studio-core/src/analysis.rs`（仅注释核对） | **Scope:** M

### Task 5: UI —— 设置页 + 作者声音 AI 区

**Acceptance criteria:**
- 设置页：端点/model/key 表单（key 显示打码、留空=不改），标「文本将发送给所配置的第三方端点」
- 分析页可选「AI 分析（Quick，3 项）」开关进 `analyze_project` 的 options
- `VoiceSection` 新 Panel：描述 + model/时间 + 「AI 生成，非测量；不参与评分与清单」；失败态可重试；`types.ts` / `analysis-shape.ts` 把三个 `*_ai` 字段当**可选**（旧缓存缺它不算坏形状）

**Verification:**
- [x] `analysis-shape.test.ts` 补「缺/null `*_ai` 不误报」
- [x] 手动：未启用/成功/失败三态检查

**Dependencies:** 4 | **Files:** `src/components/analysis/VoiceSection.tsx`、`src/types.ts`、`src/lib/analysis-shape.ts`(+test)、设置页组件 | **Scope:** M

### Task 6: UI —— 弧线 / 主题面板的 AI 标注区

**Acceptance criteria:**
- 结构/弧线面板与主题面板各加同款 AI Panel（口径文案与 Task 5 一致）；skipped 态显示原因（如「纯文本导入，弧线线读不到」）
- 证据章节名点击跳回对应章节锚点

**Verification:**
- [x] 手动：三态 + 跳转检查

**Dependencies:** 5 | **Files:** 弧线/主题 Section 组件 | **Scope:** S

### Task 7: 双书对比并排 AI 文风描述

**Description:** 用户拍板项 3：对比页并排展示两本书的 AI 文风描述。

**Acceptance criteria:**
- compare 视图「作者声音」区并排两书 `voice_ai.text`；**只读缓存**（`analyze_projects` 既有口径），绝不为对比出网
- 任一书未生成/失败 → 该侧显示「未生成」/失败说明，另一侧照常；对比导出（Markdown/PDF）同步带上
- 弧线/主题对比默认**不**展示 AI（保持数字对比纯度，候选后置）

**Verification:**
- [x] 手动：两书都有/一本缺失两态检查 + 导出检查
- **Dependencies:** 4, 5 | **Files:** compare 视图组件、compare 导出 | **Scope:** M

### Task 8: 报告导出带 AI 章节

**Acceptance criteria:**
- 报告末尾新增「AI 分析」节，仅列出已存在的任务；节首注明「AI 生成，非测量」与 model/prompt_version；HTML/PDF 自动跟随；知识球导出不含
- 失败/skipped 任务在节内注明状态，与 UI 口径一致

**Verification:**
- [x] 导出一次报告，Markdown/HTML/PDF 三处一致

**Dependencies:** 4 | **Files:** `crates/studio-report/src/*` | **Scope:** S

### Task 9: 文档同步

**Acceptance criteria:**
- development.md：§6.5 缓存键补三个 `*-ai` 维度；新增 §6.x「AI 描述的口径」（非测量、Quick=3 任务、并行与失败、prompt_version 入键、对比只读缓存）；§4.1 command 表补 `get/set_llm_config`
- product-design.md：§6.5.2 三个任务标已接线（Deep 的 8 任务标未实现）；M4 追加完成项；§6.5.2 prompt 规模与实现对齐
- studio-core `LlmTier` 注释与实现核对（Quick 已是 3 任务，应无需改）

**Dependencies:** 4, 5, 6, 7, 8 | **Files:** `docs/development.md`、`docs/product-design.md` | **Scope:** S

## Risks and Mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| LLM 非确定性破坏「同输入同输出」立场 | High | 命中即复用、仅 force 重跑；payload 带 model+prompt_version；UI 标注 AI 生成 |
| 稿件发给第三方端点的隐私问题 | High | 默认 `LlmTier::None`；设置页明示发送目标；密钥打码存储读取、不落日志 |
| 三任务串行导致延迟堆到 ~60s | Med | 并行发出，目标 ~20s（与合约注释一致）+ `ai-progress` 事件 |
| 单任务失败污染主流程/对比 | Med | tagged 状态入 payload；compare_check 守逐位一致 |
| arc/theme prompt 喂入统计口径漂移 | Med | prompt 只读既有 Stats 结构体，不重算；source/readable 门与统计侧同源 |

## Open Questions

（原三项已拍板，见「已拍板决定」；Deep 档 8 任务与弧线/主题对比展示留作 Phase 4 候选，不阻塞本计划。）

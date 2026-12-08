# MCP 面（agent 面）

NarrativeStudio 的第四张面：把读与分析交给 agent。与桌面、Web、API 三面
同一套 `studio-pipeline`、同一把 DuckDB 锁、同一份缓存语义——agent 看到
的数字和桌面端导出里的逐字节同源。

## 跑法

传输是 stdio：MCP 客户端拉起 `studio-mcp` 子进程，经标准输入输出说话。
仓库根有 `.mcp.json` 样例，`command` 指向 `scripts/mcp-server.sh`
（按需构建、解析仓库根、exec 二进制）。数据库位置与其他三面同一句话：
`STUDIO_DB_PATH` 覆盖，缺省 `~/Library/Application Support/com.narrativeos.studio/narrative_studio.duckdb`。

**共存提醒**：DuckDB 单写锁。桌面端开着时 agent 拉起 studio-mcp 会报
「Conflicting lock」——关掉桌面端，或用挂了命令面的桌面进程（4808 的
Web 面与 MCP 面互为替代：前者给浏览器，后者给 agent）。

## 六个工具

| 工具 | 语义 | 出网？ |
|---|---|---|
| `list_projects` | 库里有谁：UUID、名称、字数、章节数、时间戳 | 否 |
| `analyze_project` | 统计分析（缓存感知，`force` 重写） | 否 |
| `get_ai_analysis` | 读 AI 描述缓存（八维） | **绝不出网** |
| `run_ai_analysis` | 生成 AI 描述：`quick` 三任务 / `deep` 八任务 | 是（唯一出网的工具） |
| `report_markdown` | 单项目报告，与桌面导出同源，存进同一张表 | 否 |
| `compare_report` | 多项目对比：掉书点名，AI 只读缓存 | 否 |

## 铁律在这面的形态

- **AI 是描述不是测量**：`run_ai_analysis` 的返回带 status 与归因
  （模型、prompt 版本），agent 拿到的描述不进任何分数。
- **读不到就不猜**：统计侧缺数据的维度带 note 如实说；AI 没生成的维度
  是 `None`，不是编的。
- **error 不落库**：端点失败的裁决不写缓存，agent 重试自然再来。
- **不做**：导入、文件保存、知识球导出——agent 要的是读，不是写盘。

## 验收过的形态

- 真库 stdio 握手 + 六工具清单 + `list_projects` 报出真项目（2 个）。
- `analyze_project` 缓存命中（与桌面同一份八维缓存）。
- `run_ai_analysis` 缓存感知：quick 三维全在场时零出网返回。
- 单项目对比拒收带原话（「至少需要两个项目」）。
- 集成测试 `crates/studio-mcp/tests/mcp.rs`：真临时库上打工具方法本体。
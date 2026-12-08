# API 参考

studio-serve 的两张面：**测量面**（LangFixer 调用的文档级指标 sidecar）与
**命令面**（Web 端的后端，与桌面端同一 `studio-pipeline`、同一库）。

默认 `http://127.0.0.1:4808`。环境变量：

| 变量 | 作用 | 缺省 |
|---|---|---|
| `STUDIO_SIDECAR_PORT` / `STUDIO_SIDECAR_BIND` | 监听端口 / 地址 | `4808` / `127.0.0.1` |
| `STUDIO_DB_PATH` | 数据库位置 | 与桌面端同一个库（见下） |
| `STUDIO_WEB_DIR` | Web 面静态目录（含 `index.html` 才挂） | `crates/studio-app/dist` |

## 测量面（sidecar，契约见 contract/）

| 方法 | 路径 | 作用 |
|---|---|---|
| GET | `/healthz` | 存活 + 契约版本 + 能力清单 |
| GET | `/reference` | 指标契约 JSON（单一事实源） |
| POST | `/metrics` | 文本 → 指标 id + 数字 + 公式元数据 |
| POST | `/diff-report` | 前后文本 + 发现 → 对比 Markdown |

这一面只回数字与公式元数据——裁决措辞归宿主。`report_only` 指标永不进发现路径。

## 命令面（`/api`）

错误一律 400 带 `{"error": "<原话>"}`；坏输入与缺配置都在原话里点名。

| 方法 | 路径 | 对应桌面命令 | 说明 |
|---|---|---|---|
| GET | `/api/projects` | `list_projects` |
| POST | `/api/projects` | — | multipart：`file` 字段（.md/.txt 字节）+ 可选 `name`；与桌面 `import_text_file` 同一套解析 | 项目清单 |
| DELETE | `/api/projects/{id}` | `delete_project` | 删项目行 |
| GET | `/api/projects/{id}/analysis?force=true` | `analyze_project` | 全量分析；缓存按内容哈希命中，`force` 重算 |
| GET | `/api/projects/{id}/ai` | `get_ai_analysis` | 八维 AI 缓存读，绝不出网 |
| POST | `/api/projects/{id}/ai/run` | `run_ai_analysis` | body `{"force": bool, "tier": "quick"\|"deep"}`；并行执行，error 不落库 |
| GET | `/api/projects/{id}/report` | `report_generate` | 渲染 + 落库；与桌面导出逐字节同源 |
| POST | `/api/render` | — | body `{"markdown", "format": "pdf"\|"html"}` → 打印产物字节（Web 面的保存在这里） |
| POST | `/api/compare` | `compare_report_generate` | body `{"project_ids": [...]}`；对比绝不出网 |
| GET | `/api/llm/config` | `get_llm_config` | 端点/模型/是否有 key（key 永不进响应） |
| POST | `/api/llm/config` | `set_llm_config` | body `{"endpoint", "model", "api_key"?}`；留空 key 不修改 |
| GET | `/` 及其余路径 | — | Web 面静态托管（`STUDIO_WEB_DIR` 存在时） |

Web 面尚未接线（点名报「用桌面端」）：导入、保存/导出文件、
`export_knowsphere`、`analyze_t0`/`analyze_t1` 单文件分析。

## 示例

```bash
# 分析一个项目（首访现算落缓存，二访 cached:true）
curl -s localhost:4808/api/projects/71da3466-…/analysis | jq '.cached'

# Deep 档八任务（真端点出网，~50s）
curl -s -X POST localhost:4808/api/projects/71da3466-…/ai/run \
  -H 'content-type: application/json' -d '{"tier": "deep"}' | jq 'keys'

# 两本书的对比报告（只读缓存）
curl -s -X POST localhost:4808/api/compare \
  -H 'content-type: application/json' \
  -d '{"project_ids": ["71da3466-…", "e2c9f013-…"]}' | jq '.title'
```

## 数据库

命令面缺省打开与桌面端**同一个** DuckDB 库——两面读到的永远是同一份
结果的意义所在。**共存（R0）**：桌面端进程自己挂同一套路由与同一把
连接锁，桌面开着时 4808 照常服务。独立 sidecar 只在「不开桌面」的
形态下用；那时若桌面恰好开着，锁库挂不上命令面，警告后降级为纯测量
 sidecar；容器/服务器部署用 `STUDIO_DB_PATH` 指到独立卷。
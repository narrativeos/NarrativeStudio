/**
 * One `invoke`, two transports.
 *
 * 桌面端每一行都走 `@tauri-apps/api/core` 的 invoke；浏览器里没有那个桥。
 * 这个模块是第二个桥：同一个签名，桥到 studio-serve 的 `/api` 命令面。
 * 底下是同一个 `studio-pipeline`、同一个库——两面读到的永远是同一份
 * 结果，所以前端的类型在这里一行都不用改。
 *
 * 接通的命令是「读与分析」那半：项目列表、分析、AI 缓存读/执行、报告、
 * 对比、设置。保存/导出/导入那半是桌面端的（文件对话框、文件系统），
 * 在 Web 面点名报「用桌面端完成这一步」，不静默失败。
 */
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { detectBridge } from "./bridge";
import { setOffline } from "./online";

export function isTauri(): boolean {
  return (
    detectBridge(typeof window === "undefined" ? undefined : window) === "tauri"
  );
}

export async function invoke<T>(
  cmd: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  if (isTauri()) return tauriInvoke<T>(cmd, args);
  return httpInvoke<T>(cmd, args);
}

async function httpInvoke<T>(
  cmd: string,
  args: Record<string, unknown>,
): Promise<T> {
  // 批量分析没有单独的路由：逐项目走同一接口，一份失败只点名那一份——
  // 与桌面端 `ProjectAnalysisOutcome` 同一条口径。
  if (cmd === "analyze_projects") {
    const ids = args.projectIds as string[];
    if (!Array.isArray(ids)) throw new Error("analyze_projects: 缺少 projectIds");
    return Promise.all(
      ids.map(async (pid) => {
        try {
          const analysis = await httpInvoke<unknown>("analyze_project", {
            projectId: pid,
          });
          return { project_id: pid, analysis, error: null };
        } catch (e) {
          return {
            project_id: pid,
            analysis: null,
            error: e instanceof Error ? e.message : String(e),
          };
        }
      }),
    ) as Promise<T>;
  }

  const { url, init } = dispatch(cmd, args);
  let res: Response;
  try {
    res = await fetch(url, init);
    setOffline(false);
  } catch {
    // 桥这层只广播「现在通不通」；怎么说一次是界面决定的事。
    setOffline(true);
    throw new Error(
      "连不上 API 服务——studio-sidecar 在跑吗？（默认 http://127.0.0.1:4808，开发时经 vite 代理）",
    );
  }
  if (!res.ok) {
    let message = `HTTP ${res.status}：${cmd}`;
    try {
      const body = await res.json();
      if (typeof body?.error === "string") message = body.error;
    } catch {
      /* 非 JSON 错误体：状态码那句话已经够用 */
    }
    throw new Error(message);
  }
  return res.json() as Promise<T>;
}

function json(method: string, body?: unknown): RequestInit {
  return {
    method,
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  };
}

function need(args: Record<string, unknown>, cmd: string, key: string): string {
  const v = args[key];
  if (typeof v !== "string" || !v) throw new Error(`${cmd}: 缺少 ${key}`);
  return v;
}

function dispatch(
  cmd: string,
  args: Record<string, unknown>,
): { url: string; init: RequestInit } {
  const pid = () => need(args, cmd, "projectId");
  switch (cmd) {
    case "list_projects":
      return { url: "/api/projects", init: json("GET") };
    case "analyze_project":
      return {
        url: `/api/projects/${pid()}/analysis${
          args.force === true ? "?force=true" : ""
        }`,
        init: json("GET"),
      };
    case "get_ai_analysis":
      return { url: `/api/projects/${pid()}/ai`, init: json("GET") };
    case "run_ai_analysis":
      return {
        url: `/api/projects/${pid()}/ai/run`,
        init: json("POST", {
          force: args.force === true,
          tier: typeof args.tier === "string" ? args.tier : "quick",
        }),
      };
    case "report_generate":
      return { url: `/api/projects/${pid()}/report`, init: json("GET") };
    case "delete_project":
      return { url: `/api/projects/${pid()}`, init: json("DELETE") };
    case "get_llm_config":
      return { url: "/api/llm/config", init: json("GET") };
    case "set_llm_config":
      return {
        url: "/api/llm/config",
        init: json("POST", {
          endpoint: need(args, cmd, "endpoint"),
          model: need(args, cmd, "model"),
          // 桌面端参数是 apiKey（Tauri 转 snake_case），这里显式接线。
          api_key: typeof args.apiKey === "string" ? args.apiKey : undefined,
        }),
      };
    case "compare_report_generate": {
      const ids = args.projectIds;
      if (!Array.isArray(ids)) throw new Error("compare_report_generate: 缺少 projectIds");
      return { url: "/api/compare", init: json("POST", { project_ids: ids }) };
    }
    default:
      throw new Error(
        `「${cmd}」还没接上 Web 面——这一步（保存 / 导出 / 导入）是桌面端的，用桌面端完成`,
      );
  }
}
/**
 * Web 面的导入：multipart 把文件字节送上去，服务端走与桌面端
 * `import_text_file` 同一套解析（encoding_rs 解码 → 文本块切分 → 落库）。
 * 文件名杆即项目名；projectName 给「浏览器里不想用文件名」留口子。
 */
export async function importTextFileWeb(
  file: File,
  projectName?: string,
): Promise<{ project_id: string; name: string }> {
  const body = new FormData();
  body.append("file", file);
  if (projectName) body.append("name", projectName);
  const res = await fetch("/api/projects", { method: "POST", body });
  if (!res.ok) {
    // 与 invoke 的 http 路径同一条纪律：后端的原话透传，不加工。
    let message = `HTTP ${res.status}`;
    try {
      const data = await res.json();
      if (typeof data.error === "string") message = data.error;
    } catch { /* 非 JSON 错误体就报状态码 */ }
    throw new Error(message);
  }
  return res.json();
}

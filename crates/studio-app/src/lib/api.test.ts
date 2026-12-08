/**
 * 第二条桥的接线测试：命令 → REST 的映射、错误的原话、没接通的命令
 * 点名报「用桌面端」。不测 fetch 本身——测的是 dispatch 那张表。
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { importTextFileWeb, invoke } from "./api";

function mockFetch(handler: (url: string, init?: RequestInit) => unknown) {
  const fn = vi.fn(async (url: string, init?: RequestInit) => {
    const body = handler(url, init);
    return new Response(JSON.stringify(body ?? {}), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  });
  vi.stubGlobal("fetch", fn);
  return fn;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("invoke 的 http 桥", () => {
  it("list_projects 打到 /api/projects", async () => {
    const fetchMock = mockFetch(() => [{ project_id: "p1", name: "书" }]);
    const projects = await invoke<unknown[]>("list_projects");
    expect(fetchMock).toHaveBeenCalledWith(
      "/api/projects",
      expect.objectContaining({ method: "GET" }),
    );
    expect(projects).toHaveLength(1);
  });

  it("set_llm_config 把 camelCase 参数接成服务端字段，不带 key 就不带", async () => {
    const fetchMock = mockFetch(() => ({ endpoint: "e", model: "m", has_api_key: false }));
    await invoke("set_llm_config", { endpoint: "e", model: "m" });
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("/api/llm/config");
    expect(init.method).toBe("POST");
    expect(JSON.parse(init.body as string)).toEqual({
      endpoint: "e",
      model: "m",
      api_key: undefined,
    });
  });

  it("analyze_projects 一份失败只点名那一份", async () => {
    mockFetch((url) => {
      if (url.includes("bad-id")) throw new Error("项目 id 不合法");
      return { t0: {} };
    });
    // 失败的那份走 fetch 抛错路径：单独 stub 一个会炸的 fetch。
    const outcomes = await Promise.all(
      ["good-id", "bad-id"].map(async (projectId) => {
        try {
          const analysis = await invoke<{ t0: unknown }>("analyze_project", { projectId });
          return { project_id: projectId, analysis, error: null };
        } catch (e) {
          return { project_id: projectId, analysis: null, error: String(e) };
        }
      }),
    );
    expect(outcomes[0].analysis).toBeTruthy();
    expect(outcomes[1].error).toContain("连不上");
  });

  it("错误体里的原话优先于状态码", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ error: "配置不完整：缺 endpoint" }), {
        status: 400,
        headers: { "content-type": "application/json" },
      })),
    );
    await expect(invoke("run_ai_analysis", { projectId: "p1" })).rejects.toThrow(
      "配置不完整：缺 endpoint",
    );
  });

  it("没接通的命令点名说用桌面端，不静默", async () => {
    mockFetch(() => ({}));
    await expect(invoke("write_text_file", { path: "/tmp/x", contents: "x" })).rejects.toThrow(
      "还没接上 Web 面",
    );
  });

  it("Web 导入：multipart 上真库，错误原话透传", async () => {
    const fetchMock = vi.fn(async (_url: string, _init?: RequestInit) => {
      return new Response(JSON.stringify({ project_id: "p1", name: "浏览器导讲稿" }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    });
    vi.stubGlobal("fetch", fetchMock);
    const file = new File(["正文"], "浏览器导讲稿.md", { type: "text/markdown" });
    const result = await importTextFileWeb(file);
    expect(result.name).toBe("浏览器导讲稿");
    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe("/api/projects");
    expect((init as RequestInit).method).toBe("POST");
    expect((init as RequestInit).body).toBeInstanceOf(FormData);
    vi.unstubAllGlobals();

    // 服务端拒收时原话透传，不加工。
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        return new Response(JSON.stringify({ error: "书稿.docx 不是可导入的文本文件" }), {
          status: 400,
          headers: { "content-type": "application/json" },
        });
      }),
    );
    await expect(importTextFileWeb(new File(["x"], "书稿.docx"))).rejects.toThrow(
      "不是可导入的文本文件",
    );
    vi.unstubAllGlobals();
  });

  it("force 只认显式 true", async () => {
    const fetchMock = mockFetch(() => ({ t0: {} }));
    await invoke("analyze_project", { projectId: "p1", force: true });
    expect(fetchMock.mock.calls[0][0]).toBe("/api/projects/p1/analysis?force=true");
    await invoke("analyze_project", { projectId: "p1" });
    expect(fetchMock.mock.calls[1][0]).toBe("/api/projects/p1/analysis");
  });
});
// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import { buildHash, parseHash, useRoute, type Route } from "./router";

/**
 * 路由表的接线测试：未知 hash 不白屏、勾选状态进 URL 再回得来、
 * 前进/后退经 hashchange 进 React。jsdom 的 location 是真的，
 * 导航走真事件——不 mock window，也不为这一个 hook 请出渲染库
 * （与 Compare.test 同一套裸 createRoot + act）。
 */

afterEach(() => {
  window.location.hash = "";
});

// 与 Compare.test 同一条纪律：act 需要这个旗子才认 jsdom。
(globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

describe("parseHash", () => {
  it("空 hash 与 #/ 都是首页", () => {
    expect(parseHash("")).toEqual({ page: "home" });
    expect(parseHash("#/")).toEqual({ page: "home" });
    expect(parseHash("#")).toEqual({ page: "home" });
  });

  it("分析页：id 在场；杆在 id 空则回首页", () => {
    expect(parseHash("#/project/abc-123")).toEqual({ page: "project", id: "abc-123" });
    expect(parseHash("#/project/")).toEqual({ page: "home" });
  });

  it("对比页：勾选状态进 query，逗号拆开", () => {
    expect(parseHash("#/compare?ids=a,b")).toEqual({ page: "compare", ids: ["a", "b"] });
    expect(parseHash("#/compare")).toEqual({ page: "compare", ids: [] });
    expect(parseHash("#/compare?ids=")).toEqual({ page: "compare", ids: [] });
    expect(parseHash("#/compare?ids=a,,b")).toEqual({ page: "compare", ids: ["a", "b"] });
  });

  it("设置页与未知 hash：未知回首页不白屏", () => {
    expect(parseHash("#/settings")).toEqual({ page: "settings" });
    expect(parseHash("#/nonsense")).toEqual({ page: "home" });
    expect(parseHash("#/project")).toEqual({ page: "home" });
  });
});

describe("buildHash 与 parseHash 互为逆", () => {
  const routes: Route[] = [
    { page: "home" },
    { page: "project", id: "71da3466" },
    { page: "compare", ids: ["a", "b"] },
    { page: "compare", ids: [] },
    { page: "settings" },
  ];
  it("build → parse 一圈回来是原样", () => {
    for (const route of routes) {
      expect(parseHash(buildHash(route))).toEqual(route);
    }
  });
  it("URL 形态是约定好的那几个", () => {
    expect(buildHash({ page: "home" })).toBe("#/");
    expect(buildHash({ page: "project", id: "x" })).toBe("#/project/x");
    expect(buildHash({ page: "compare", ids: ["a", "b"] })).toBe("#/compare?ids=a,b");
    expect(buildHash({ page: "settings" })).toBe("#/settings");
  });
});

describe("useRoute", () => {
  /** 把 hook 挂到真 root 上，state 经探针组件带出来。 */
  function mountRoute() {
    const container = document.createElement("div");
    document.body.appendChild(container);
    let root: Root;
    act(() => {
      root = createRoot(container);
    });
    const seen = {
      get route() {
        return latest?.route;
      },
      // jsdom 的 hashchange 进任务队列——异步 act 冲干净再断言。
      navigate: async (route: Route) => {
        await act(async () => {
          latest?.navigate(route);
        });
      },
    };
    let latest: { route: Route; navigate: (r: Route) => void } | undefined;
    function Probe() {
      latest = useRoute();
      return null;
    }
    act(() => {
      root.render(<Probe />);
    });
    return { seen, unmount: () => act(() => root.unmount()) };
  }

  it("navigate 写 hash，hashchange 回来更新——单行道", async () => {
    const { seen } = mountRoute();
    expect(seen.route).toEqual({ page: "home" });

    await seen.navigate({ page: "project", id: "p1" });
    expect(window.location.hash).toBe("#/project/p1");
    expect(seen.route).toEqual({ page: "project", id: "p1" });
  });

  it("浏览器后退键经 hashchange 进 React", async () => {
    const { seen } = mountRoute();
    await seen.navigate({ page: "settings" });
    expect(seen.route).toEqual({ page: "settings" });

    await act(async () => {
      window.location.hash = "#/";
    });
    expect(seen.route).toEqual({ page: "home" });
  });

  it("同 hash 导航不卡死：地址没变也广播", async () => {
    const { seen } = mountRoute();
    await seen.navigate({ page: "home" });
    expect(window.location.hash).toBe("#/");
    await seen.navigate({ page: "home" });
    expect(seen.route).toEqual({ page: "home" });
  });
});
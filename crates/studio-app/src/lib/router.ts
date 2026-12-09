/**
 * 手写 hash 路由——不引 react-router 的那半个 app 只需要这一百来行。
 *
 * 路由进 URL 换来三件事：刷新停在原页、深链接可分享、前进/后退
 * 可用。纯函数 parse/build 各自可测；useRoute 只负责把 hashchange
 * 接进 React。
 *
 * 路由表：
 *   #/                     首页
 *   #/project/{id}         分析页
 *   #/compare?ids=a,b      对比页（勾选状态可分享）
 *   #/settings             设置
 * 未知 hash 回首页，不白屏。
 */
import { useCallback, useEffect, useState } from "react";

export type Route =
  | { page: "home" }
  | { page: "project"; id: string }
  | { page: "compare"; ids: string[] }
  | { page: "settings" };

const HOME: Route = { page: "home" };

export function parseHash(rawHash: string): Route {
  const hash = rawHash.startsWith("#") ? rawHash.slice(1) : rawHash;
  const [path, query] = hash.split("?");
  if (path === "" || path === "/") return HOME;
  if (path.startsWith("/project/")) {
    const id = path.slice("/project/".length);
    return id ? { page: "project", id } : HOME;
  }
  if (path === "/compare") {
    const ids = new URLSearchParams(query ?? "").get("ids") ?? "";
    const list = ids.split(",").filter((v) => v.length > 0);
    return { page: "compare", ids: list };
  }
  if (path === "/settings") return { page: "settings" };
  return HOME;
}

export function buildHash(route: Route): string {
  switch (route.page) {
    case "home":
      return "#/";
    case "project":
      return `#/project/${route.id}`;
    case "compare":
      return route.ids.length > 0
        ? `#/compare?ids=${route.ids.join(",")}`
        : "#/compare";
    case "settings":
      return "#/settings";
  }
}

/** 当前路由 + 导航函数。navigate 写 hash，hashchange 回来更新状态——
 * 单行道，不存在第二份真相。同 hash 导航直接广播（点侧栏当前页不卡死）。 */
export function useRoute() {
  const [route, setRoute] = useState<Route>(() => parseHash(window.location.hash));

  useEffect(() => {
    const onChange = () => setRoute(parseHash(window.location.hash));
    window.addEventListener("hashchange", onChange);
    return () => window.removeEventListener("hashchange", onChange);
  }, []);

  const navigate = useCallback((next: Route) => {
    const hash = buildHash(next);
    if (window.location.hash === hash) {
      // 地址没变也广播一次：组件可能等着这次「导航」收尾。
      setRoute(next);
      return;
    }
    window.location.hash = hash; // 触发 hashchange → setRoute
  }, []);

  return { route, navigate };
}
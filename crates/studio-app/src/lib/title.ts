/**
 * 页面标题跟着路由走。
 *
 * 浏览器把标题当历史记录的铭牌——十几个标签页里全是
 * 「NarrativeStudio」时，「哪一个是我刚打开的那本书」只能靠猜。
 * 纯函数住在这里，DOM 的那一行（document.title = …）住 App。
 */
import type { Route } from "./router";

const BASE = "NarrativeStudio";

interface TitleProject {
  project_id: string;
  name: string;
}

export function documentTitle(
  route: Route,
  projects: Pick<TitleProject, "project_id" | "name">[],
): string {
  switch (route.page) {
    case "project": {
      const name = projects.find((p) => p.project_id === route.id)?.name;
      // 读不到名字就不猜：标题退回基名，宁可不点名也不点错名。
      return name ? `${name} · ${BASE}` : BASE;
    }
    case "compare":
      return `对比 · ${BASE}`;
    case "settings":
      return `设置 · ${BASE}`;
    default:
      return BASE;
  }
}
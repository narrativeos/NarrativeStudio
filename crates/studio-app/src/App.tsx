import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { invoke } from "./lib/api";
import Sidebar from "./components/Sidebar";
import Home from "./pages/Home";
import Analysis from "./pages/Analysis";
import Compare from "./pages/Compare";
import Settings from "./pages/Settings";
import { readBridge } from "./lib/bridge";
import { useRoute } from "./lib/router";
import { documentTitle } from "./lib/title";
import { isOffline, setOffline, subscribeOnline } from "./lib/online";
import { applyTheme, readChoice, writeChoice, type ThemeChoice } from "./lib/theme";
import type { Project } from "./types";

function App() {
  // 路由就是导航：view / selectedProjectId / compareSelection 三根线
  // 都从 URL 来——刷新停在原页、深链接可分享、后退键可用。React 里
  // 不再存第二份真相。
  const { route, navigate } = useRoute();
  const view = route.page;
  const selectedProjectId = route.page === "project" ? route.id : null;
  const compareSelection =
    route.page === "compare" ? new Set(route.ids) : new Set<string>();
  const [projects, setProjects] = useState<Project[]>([]);
  const [themeChoice, setThemeChoice] = useState<ThemeChoice>(() =>
    readChoice(localStorage),
  );
  const [problem, setProblem] = useState<string | null>(null);
  // Read once per render rather than kept in state: the bridge is decided by
  // which window this is and cannot change while the window is open.
  const bridge = readBridge();
  // 浏览器里没有 Tauri 桥，但可能有 HTTP 桥：同一个前端对着
  // studio-serve 的 /api 命令面跑（开发时经 vite 代理，部署时同源）。
  // 探测一次，探测到了就走 api.ts 的第二条桥，不再摆那页解释。
  const [httpBridge, setHttpBridge] = useState(false);
  // 探测还在路上时别摆解释页——浏览器里那一闪的解释页读起来像坏了，
  // 其实是门还没探完。pending 期间摆骨架，探完再定性。
  const [probeSettled, setProbeSettled] = useState(false);
  const offline = useSyncExternalStore(subscribeOnline, isOffline, isOffline);

  // 页面标题跟着路由走：浏览器把标题当历史记录的铭牌，十几个标签页
  // 里全是基名时只能靠猜。
  useEffect(() => {
    document.title = documentTitle(route, projects);
  }, [route, projects]);

  // The pick lives in React; the OS preference lives in a media query that can
  // change while the window is open, so both are re-applied together.
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const paint = () => applyTheme(themeChoice, media.matches);
    paint();
    media.addEventListener("change", paint);
    return () => media.removeEventListener("change", paint);
  }, [themeChoice]);

  const chooseTheme = useCallback((choice: ThemeChoice) => {
    writeChoice(localStorage, choice);
    setThemeChoice(choice);
  }, []);

  /**
   * Say something went wrong, without stopping anyone.
   *
   * This was `window.alert`. A modal native dialog freezes the whole window,
   * cannot be dismissed with Escape, takes focus away from whatever the reader
   * was in the middle of, and repeats itself for every failure in a row — which
   * for a failed batch of imports means clicking through the same box many
   * times. A banner states it once, stays until dismissed, and leaves the page
   * usable underneath.
   */
  const reportProblem = useCallback((message: string) => {
    console.error(message);
    setProblem(message);
  }, []);

  const loadProjects = useCallback(async () => {
    try {
      const result = await invoke<Project[]>("list_projects");
      setProjects(result);
    } catch (e) {
      // A list that comes back empty because the command failed is not an empty
      // library, and the empty state would cheerfully invite a first import.
      reportProblem(`读取项目列表失败：${String(e)}`);
    }
  }, [reportProblem]);

  useEffect(() => {
    // Nothing here can succeed without the bridge, and trying produces a banner
    // per command that looks like damaged data. See `lib/bridge.ts`.
    if (bridge === "none" && !httpBridge) return;
    // `loadProjects` sets state only after its awaited `invoke` resolves, so
    // nothing cascades a render from inside the effect itself; the rule cannot
    // see past the async boundary.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    loadProjects();
    // `bridge` cannot change while the window is open, so this still runs once;
    // naming it keeps the effect honest rather than widening an existing warning.
  }, [bridge, httpBridge, loadProjects]);

  // 只探一次：探测本身是一次无害的 GET，成了就把门打开，败了维持
  // 解释页。放在状态里而不是模块级：StrictMode 重跑也不多探。
  useEffect(() => {
    if (bridge !== "none") return;
    let cancelled = false;
    fetch("/api/projects")
      .then((res) => {
        if (!cancelled && res.ok) setHttpBridge(true);
      })
      .catch(() => {
        /* 连不上就是连不上：解释页继续摆着 */
      })
      .finally(() => {
        if (!cancelled) setProbeSettled(true);
      });
    return () => {
      cancelled = true;
    };
  }, [bridge]);

  // 离线重连：离线态下每 5 秒戳一次，戳通了自己把门打开、把列表
  // 重新读回来——常驻横幅的另一半是它真的会消失。
  useEffect(() => {
    if (!offline || bridge !== "none") return;
    const timer = setInterval(async () => {
      try {
        const res = await fetch("/api/projects");
        if (res.ok) {
          setOffline(false);
          await loadProjects();
        }
      } catch {
        /* 还是不通：横幅继续摆着 */
      }
    }, 5000);
    return () => clearInterval(timer);
  }, [offline, bridge, loadProjects]);

  async function deleteProject(id: string) {
    try {
      await invoke("delete_project", { projectId: id });
      if (route.page === "project" && route.id === id) {
        navigate({ page: "home" });
      }
      await loadProjects();
    } catch (e) {
      reportProblem(`删除项目失败：${String(e)}`);
    }
  }

  const selectProject = useCallback(
    (id: string) => navigate({ page: "project", id }),
    [navigate],
  );

  const goHome = useCallback(() => navigate({ page: "home" }), [navigate]);

  const enterCompare = useCallback(
    () =>
      navigate({
        page: "compare",
        ids: route.page === "compare" ? route.ids : [],
      }),
    [navigate, route],
  );

  // Settings is its own view rather than a modal: the LLM form is the only
  // form that must survive while the project pages stay put underneath.
  const openSettings = useCallback(
    () => navigate({ page: "settings" }),
    [navigate],
  );

  const exitSettings = useCallback(() => navigate({ page: "home" }), [navigate]);

  const exitCompare = useCallback(() => navigate({ page: "home" }), [navigate]);

  const toggleCompare = useCallback(
    (id: string) => {
      const ids = route.page === "compare" ? route.ids : [];
      const next = ids.includes(id) ? ids.filter((v) => v !== id) : [...ids, id];
      navigate({ page: "compare", ids: next });
    },
    [navigate, route],
  );

  if (bridge === "none" && !probeSettled) {
    // 探测期骨架：探测本身是一次无害的 GET，本地几百毫秒——骨架
    // 闪一下就过去，好过解释页闪一下又消失。
    return (
      <div className="p-6" aria-busy="true">
        <div className="max-w-2xl space-y-3">
          <div className="h-8 w-64 rounded-md bg-fill/60 animate-pulse" />
          <div className="h-24 rounded-md bg-fill/40 animate-pulse" />
          <div className="h-24 rounded-md bg-fill/40 animate-pulse" />
        </div>
      </div>
    );
  }

  if (bridge === "none" && !httpBridge) {
    // Its own page rather than a banner, because a banner leaves an empty project
    // list underneath that reads as the library being empty. Nothing in this
    // window can be made to work, and the reason is which window it is.
    return (
      <div className="p-6">
        <div className="max-w-2xl p-4 rounded-lg border border-warn/40 bg-warn/15 text-sm">
          <h2 className="font-semibold mb-2">这个窗口没有连到 Tauri 后端</h2>
          <p className="mb-2">
            项目列表、导入和分析都要经过 Tauri 注入的 IPC 桥，而这个窗口里没有它。所以这里不会列出项目，也不是数据读坏了。
          </p>
          <p className="mb-2">
            若你是在浏览器里打开 <code className="font-mono text-xs">http://localhost:1422</code>
            ：那只能调样式和组件。要跑真实数据，请起完整的开发实例：
          </p>
          <pre className="font-mono text-xs mb-3 whitespace-pre-wrap">
            cd crates/studio-app && pnpm tauri dev
          </pre>
          <p>
            或在 VS Code 里用 launch.json 的「调试 Rust（Tauri 主进程）」。若这条提示出现在应用自己的窗口里，说明前后端不是同一次构建，重跑上面那条命令即可。
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-screen w-screen">
      {/* 跳过链接：hash 路由下 href="#main" 会被路由当新地址，所以不导航、
          只移焦点——屏幕阅读器/键盘用户第一个 Tab 落在它身上，回车直达。 */}
      <button
        onClick={() => document.getElementById("main")?.focus()}
        className="sr-only focus:not-sr-only focus:absolute focus:left-2 focus:top-2 focus:z-50 focus:px-3 focus:py-2 focus:rounded-md focus:bg-accent focus:text-white"
      >
        跳到主内容
      </button>
      <Sidebar
        projects={projects}
        view={view}
        selectedProjectId={selectedProjectId}
        compareSelection={compareSelection}
        onSelectProject={selectProject}
        onEnterCompare={enterCompare}
        onExitCompare={exitCompare}
        onToggleCompare={toggleCompare}
        onDeleteProject={deleteProject}
        themeChoice={themeChoice}
        onThemeChoice={chooseTheme}
        onOpenSettings={openSettings}
        onExitSettings={exitSettings}
      />
      <main id="main" tabIndex={-1} className="flex-1 overflow-auto focus:outline-none">
        {/* The padding lives inside the scroller rather than on it: a sticky
            element offsets from the scrollport's padding edge, so padding on
            `main` itself would leave a band above the dimension bar that the
            page scrolls through. */}
        <div className="p-6">
          {offline && bridge === "none" && (
            <div
              role="status"
              className="mb-4 flex items-center gap-3 p-3 rounded-lg border border-warn/40 bg-warn/15 text-sm text-warn"
            >
              <span className="flex-1">
                API 服务离线——studio-sidecar 掉线了。每 5 秒重连一次，
                戳通会自动恢复并重新读回列表。
              </span>
            </div>
          )}
          {problem && (
            <div
              role="alert"
              className="mb-4 flex items-start gap-3 p-3 rounded-lg border border-bad/40 bg-bad/15 text-sm text-bad"
            >
              <p className="flex-1">{problem}</p>
              <button
                onClick={() => setProblem(null)}
                aria-label="关闭提示"
                className="shrink-0 px-1.5 py-0.5 rounded hover:bg-fill/50"
              >
                ✕
              </button>
            </div>
          )}
          {view === "home" && (
            <Home projects={projects} onOpenProject={selectProject} onImported={loadProjects} />
          )}
          {view === "project" && selectedProjectId && (
            <Analysis projectId={selectedProjectId} onBack={goHome} />
          )}
          {view === "compare" && <Compare selection={compareSelection} />}
          {view === "settings" && <Settings />}
        </div>
      </main>
    </div>
  );
}

export default App;

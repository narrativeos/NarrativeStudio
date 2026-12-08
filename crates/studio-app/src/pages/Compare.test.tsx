// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import Compare from "./Compare";

/**
 * When the comparison runs.
 *
 * Analyzing several full books is the most expensive thing this app does, so
 * ticking checkboxes must not trigger it — only 开始对比 does. These cases pin
 * that boundary: quiet on mount, one call per click, retried on re-click.
 */

const calls: [string, unknown][] = [];
const invokeMock = vi.fn(async (cmd: string, args?: unknown) => {
  calls.push([cmd, args]);
  return [
    { project_id: "p1", analysis: null, error: "stub" },
    { project_id: "p2", analysis: null, error: "stub" },
  ];
});

// 桥本身（lib/api.ts）不再是替身对象：替的是它后面的两条运输——
// 桌面端 mock 住 tauri invoke，Web 面的 fetch 由用例自己 stub。
vi.mock("../lib/api", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
  isTauri: () => true,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: async () => null,
}));

let root: Root | undefined;
const host = document.createElement("div");
document.body.append(host);

/** React 19 only flushes effects synchronously when told it is an act env. */
function render(node: React.ReactNode) {
  if (!root) {
    act(() => {
      root = createRoot(host);
    });
  }
  act(() => {
    root!.render(node);
  });
}

function text() {
  return host.textContent ?? "";
}

async function click(el: Element | null) {
  expect(el).toBeTruthy();
  await act(async () => {
    (el as HTMLElement).dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
}

beforeEach(() => {
  // Fresh root per case: run state from a previous case must not decide
  // whether this one starts from the idle prompt or from earlier results.
  if (root) {
    act(() => {
      root!.unmount();
    });
    root = undefined;
  }
  (globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT =
    true;
  host.replaceChildren();
  calls.length = 0;
  invokeMock.mockClear();
});

describe("Compare 开始对比", () => {
  it("does not analyze until the button is clicked", async () => {
    render(<Compare selection={new Set(["p1", "p2"])} />);
    expect(calls).toHaveLength(0);
    expect(text()).toContain("点击「开始对比」开始分析");

    await click(host.querySelector("button"));
    expect(calls).toEqual([["analyze_projects", { projectIds: ["p1", "p2"] }]]);
    expect(text()).toContain("未能完成分析");
  });

  it("re-clicking the same selection starts a fresh run", async () => {
    render(<Compare selection={new Set(["p1", "p2"])} />);
    await click(host.querySelector("button"));
    await click(host.querySelector("button"));
    expect(calls).toHaveLength(2);
  });

  it("marks results stale when the selection changes after a run", async () => {
    const selection = new Set(["p1", "p2"]);
    render(<Compare selection={selection} />);
    await click(host.querySelector("button"));
    render(<Compare selection={new Set(["p1", "p2", "p3"])} />);
    expect(calls).toHaveLength(1);
    expect(text()).toContain("所选项目已变更");
  });
});

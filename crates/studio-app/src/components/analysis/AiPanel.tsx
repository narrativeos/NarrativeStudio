import { useMemo } from "react";
import { Panel } from "../Cards";
import {
  buildCitationSource,
  findTextOccurrence,
  jumpTo,
  splitOnCitations,
} from "../../lib/citation";
import type { AiTask } from "../../types";

interface AiPanelProps {
  /** The panel's own heading, e.g. 「文风描述（AI）」. */
  title: string;
  /** The cached task for this dimension; null means never generated. */
  task: AiTask | null;
  /** A Quick run for this project is in flight. */
  running: boolean;
  /** This task's provisional status while the run is in flight. */
  inFlight?: string;
  /** Trigger a run; `force` re-evaluates a cached ok/skipped verdict. */
  onRun: (force?: boolean) => void;
  /** A run-level failure, e.g. the endpoint is not configured. */
  error?: string | null;
  /**
   * Chapter names the 描述 may cite: cited runs become buttons that jump to
   * the first measured table printing that chapter. Without this list the
   * text renders plain, which is exactly right for 文风描述 — its samples
   * are paragraphs, not chapters.
   */
  citations?: string[];
  /** Where to land when the cited chapter appears nowhere on the page. */
  fallbackAnchor?: string;
}

/**
 * One LLM task as the UI shows it — Quick tier or Deep tier alike.
 *
 * The 铁律 in component form: whatever this panel renders is a description,
 * never a measurement — the label 「AI 生成，非测量」 sits on every generated
 * answer, and nothing here touches a score or the checklist. The four states
 * answer the four different questions: 未生成 invites a first run; `skipped`
 * says what the gate could not read and invites a re-evaluation, not a
 * retry; `error` is a transient world-state and a retry is exactly right;
 * `ok` attributes itself with model and time so a cached answer never floats
 * free of its origin.
 */
function AiPanel({
  title,
  task,
  running,
  inFlight,
  onRun,
  error,
  citations,
  fallbackAnchor,
}: AiPanelProps) {
  const generating = running && inFlight === undefined;
  const source = useMemo(() => buildCitationSource(citations ?? []), [citations]);

  function jumpToCitation(name: string) {
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const hit = findTextOccurrence(name, document.querySelector("main") ?? document.body);
    if (hit) {
      jumpTo(hit, reduce);
      return;
    }
    if (fallbackAnchor) {
      const anchor = document.getElementById(fallbackAnchor);
      if (anchor) jumpTo(anchor, reduce);
    }
  }

  return (
    <Panel title={title}>
      <div className="flex flex-wrap items-center gap-2 mb-2">
        <span className="px-2 py-0.5 rounded border border-accent/40 bg-accent-soft text-accent text-xs">
          AI 生成，非测量
        </span>
        <span className="text-xs text-text-muted">不参与评分与清单。</span>
      </div>

      {task?.status === "ok" && (
        <div>
          <p className="text-sm whitespace-pre-wrap leading-relaxed">
            {source
              ? splitOnCitations(task.text, source).map((seg, i) =>
                  seg.cited ? (
                    <button
                      key={i}
                      onClick={() => jumpToCitation(seg.part)}
                      className="text-accent underline decoration-dotted underline-offset-2 hover:decoration-solid"
                      title="跳到这一章在测量表格里出现的位置"
                    >
                      {seg.part}
                    </button>
                  ) : (
                    <span key={i}>{seg.part}</span>
                  ),
                )
              : task.text}
          </p>
          <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-text-muted">
            <span className="font-mono">{task.model}</span>
            <span aria-hidden>·</span>
            <span>{new Date(task.generated_at).toLocaleString()}</span>
            <span className="font-mono">{task.prompt_version}</span>
            <button
              onClick={() => onRun(true)}
              disabled={running}
              className="ml-auto px-2 py-0.5 rounded bg-fill/60 hover:bg-fill text-text transition-colors disabled:opacity-50"
              title="忽略缓存，重新生成这一任务"
            >
              重新生成
            </button>
          </div>
        </div>
      )}

      {task?.status === "skipped" && (
        <div className="flex items-start gap-3">
          <p className="flex-1 text-sm text-text-muted">{task.reason}</p>
          <button
            onClick={() => onRun(true)}
            disabled={running}
            className="shrink-0 px-2 py-0.5 rounded bg-fill/60 hover:bg-fill text-text transition-colors disabled:opacity-50"
            title="重新按当前统计判断能否生成"
          >
            再判断一次
          </button>
        </div>
      )}

      {task?.status === "error" && (
        <div className="flex items-start gap-3">
          <p className="flex-1 text-sm text-bad whitespace-pre-wrap">{task.message}</p>
          <button
            onClick={() => onRun()}
            disabled={running}
            className="shrink-0 px-2 py-0.5 rounded bg-fill/60 hover:bg-fill text-text transition-colors disabled:opacity-50"
            title="失败的任务不进缓存，重试会重新出网"
          >
            重试
          </button>
        </div>
      )}

      {task === null && (
        <div className="flex items-start gap-3">
          <p className="flex-1 text-sm text-text-muted">
            {generating
              ? "生成中：文本将发给所配置的端点，各任务并行，各自落地各自显示。"
              : "这份稿子还没有生成过。生成后，这里是一段读稿描述，不是评分。"}
          </p>
          <button
            onClick={() => onRun()}
            disabled={running}
            className="shrink-0 px-2 py-0.5 rounded bg-accent-soft text-accent hover:bg-accent hover:text-surface transition-colors disabled:opacity-50"
          >
            {generating ? "生成中…" : "生成"}
          </button>
        </div>
      )}

      {running && inFlight !== undefined && task !== null && (
        <p className="mt-2 text-xs text-text-muted">本轮此任务：{inFlight}</p>
      )}

      {error && (
        <p className="mt-2 text-xs text-bad whitespace-pre-wrap">{error}</p>
      )}
    </Panel>
  );
}

export default AiPanel;

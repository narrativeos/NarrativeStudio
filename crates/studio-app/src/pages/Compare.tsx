import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { entityTotal, formatFixed, formatInt, formatPercent, wordsMeasured } from "../lib/format";
import { unionCounts, type UnionRow } from "../lib/compare";
import { ScalesIcon } from "../components/Icon";
import type { ProjectAnalysis, ProjectAnalysisOutcome } from "../types";

interface CompareProps {
  selection: Set<string>;
}

function Compare({ selection }: CompareProps) {
  // Analysis runs only when the user asks for it: ticking projects is cheap,
  // running a full analysis bundle over several big books is not. A run is
  // tagged with the selection signature it was started for, so a stale
  // response from an earlier run can never render under a newer one, and
  // changing the selection after a run marks the results stale instead of
  // silently re-analyzing.
  const [run, setRun] = useState<{ id: string; key: string } | null>(null);
  const [result, setResult] = useState<{
    id: string;
    outcomes: ProjectAnalysisOutcome[];
  } | null>(null);
  const [failure, setFailure] = useState<{ id: string; message: string } | null>(null);

  const selectedIds = useMemo(() => Array.from(selection), [selection]);
  const depKey = selectedIds.join(",");
  const enoughSelected = selectedIds.length >= 2;

  // Monotonic counter so clicking 开始对比 again on an unchanged selection
  // starts a fresh run instead of being a no-op on the effect dependency.
  const nonce = useRef(0);
  const startRun = () => {
    nonce.current += 1;
    setRun({ id: `${depKey}#${nonce.current}`, key: depKey });
  };

  useEffect(() => {
    if (!run) return;
    const runId = run.id;
    const projectIds = run.key.split(",");
    let cancelled = false;
    async function doRun() {
      try {
        const outcomes = await invoke<ProjectAnalysisOutcome[]>("analyze_projects", {
          projectIds,
        });
        if (!cancelled) setResult({ id: runId, outcomes });
      } catch (e) {
        if (!cancelled) setFailure({ id: runId, message: String(e) });
      }
    }
    doRun();
    return () => {
      cancelled = true;
    };
  }, [run]);

  const outcomes = run && result?.id === run.id ? result.outcomes : null;
  const error = run && failure?.id === run.id ? failure.message : null;
  const running = run !== null && result?.id !== run.id && failure?.id !== run.id;
  // The selection moved on since the results were computed: the results
  // stand, but they describe a different set of projects now.
  const stale = run !== null && run.key !== depKey;
  // One project's failure no longer voids the batch: the columns that could
  // answer are shown, and the ones that could not are named below.
  const data = outcomes
    ? outcomes.flatMap((o) => (o.analysis ? [o.analysis] : []))
    : null;
  const failures = (outcomes ?? []).filter((o) => o.error);

  const metrics: { label: string; value: (a: ProjectAnalysis) => string }[] = [
    // A text-only project has no segmentation and no entities, so these two are
    // gaps in the input rather than measurements; 0 would compare as a count.
    {
      label: "词数",
      value: (a) => (wordsMeasured(a.t0) ? formatInt(a.t0.word_count) : "未测量"),
    },
    {
      label: "标点",
      value: (a) => (wordsMeasured(a.t0) ? formatInt(a.t0.punctuation_count ?? 0) : "未测量"),
    },
    { label: "文本块", value: (a) => formatInt(a.t0.block_count) },
    { label: "段落数", value: (a) => formatInt(a.t1.section_count) },
    {
      label: "实体",
      value: (a) => (a.setting.places_measured ? formatInt(entityTotal(a.t0)) : "未测量"),
    },
    { label: "名词信号", value: (a) => formatInt(a.t0.noun_signal_count) },
    { label: "平均句长", value: (a) => formatFixed(a.t0.avg_sentence_length) },
    // Author voice is what carries across projects: the same habits whatever the
    // story is about. None of these is a ranking.
    { label: "句长离散", value: (a) => formatFixed(a.voice.sentence_cv, 2) },
    { label: "每句子句数", value: (a) => formatFixed(a.voice.clauses_per_sentence, 2) },
    {
      label: "第一人称占比",
      value: (a) => formatPercent(a.voice.pronouns.first_share),
    },
    { label: "综合评估", value: (a) => formatFixed(a.assessment.overall, 1) },
  ];

  // Each list compared is a project's own top-N table. A word a project did
  // not report is not a zero — it ranked below that project's cut — so the
  // cells distinguish the two.
  const topWords = useMemo(
    () =>
      unionCounts(
        (data ?? []).map((a) => ({ projectId: a.project_id, counts: a.t0.top_words })),
        20
      ),
    [data]
  );
  const topPunctuation = useMemo(
    () =>
      unionCounts(
        (data ?? []).map((a) => ({
          projectId: a.project_id,
          counts: a.t0.top_punctuation ?? [],
        })),
        12
      ),
    [data]
  );

  return (
    <div>
      <div className="mb-4 flex items-end justify-between">
        <div>
          <h2 className="flex items-center gap-2 text-xl font-semibold">
            <ScalesIcon className="h-5 w-5" />
            多项目对比
          </h2>
          <p className="text-xs text-text-muted mt-1">
            已选 {selection.size} 个项目
            {selection.size < 2 ? "（请从左侧勾选至少 2 个）" : ""}
          </p>
        </div>
        {enoughSelected && (
          <button
            onClick={startRun}
            disabled={running}
            className="px-4 py-2 bg-accent-soft text-accent rounded-md hover:bg-accent hover:text-surface transition-colors disabled:opacity-50"
          >
            {running ? "分析中…" : run ? "重新对比" : "开始对比"}
          </button>
        )}
      </div>

      {selection.size < 2 ? (
        <div className="text-center py-12 text-text-muted">
          <p className="mb-4 flex justify-center">
            <ScalesIcon className="h-12 w-12" />
          </p>
          <p>从左侧勾选至少 2 个项目进行对比。</p>
        </div>
      ) : !run ? (
        <div className="text-center py-12 text-text-muted">
          <p className="mb-4 flex justify-center">
            <ScalesIcon className="h-12 w-12" />
          </p>
          <p>已勾选 {selection.size} 个项目，点击「开始对比」开始分析。</p>
        </div>
      ) : (
        <>
          {running && <div className="text-text-muted mb-4">分析中…</div>}
          {stale && !running && (
            <div className="text-warn mb-4 text-sm">
              所选项目已变更，点击「开始对比」更新结果。
            </div>
          )}
          {error && (
            <div className="text-bad mb-4">
              <p>对比失败：</p>
              <pre className="text-xs mt-2 whitespace-pre-wrap">{error}</pre>
            </div>
          )}
          {failures.length > 0 && (
            <div className="text-warn mb-4 text-sm">
              <p>{failures.length} 个项目未能完成分析，其余项目照常对比：</p>
              {failures.map((f) => (
                <pre
                  key={f.project_id}
                  className="text-xs mt-1 whitespace-pre-wrap"
                >
                  {f.error}
                </pre>
              ))}
            </div>
          )}
          {data && data.length >= 2 && (
            <div className="space-y-6">
              <div className="overflow-x-auto">
                <table className="w-full text-sm border-collapse">
                  <thead>
                    <tr>
                      <th className="text-left px-3 py-2 text-text-muted font-medium border-b border-line">
                        指标
                      </th>
                      {data.map((a) => (
                        <th
                          key={a.project_id}
                          className="text-right px-3 py-2 text-accent font-medium border-b border-line"
                        >
                          {a.name}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {metrics.map((m) => (
                      <tr key={m.label}>
                        <td className="px-3 py-2 text-text-muted border-b border-line/50">
                          {m.label}
                        </td>
                        {data.map((a) => (
                          <td
                            key={a.project_id}
                            className="px-3 py-2 text-right border-b border-line/50"
                          >
                            {m.value(a)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              <UnionList
                title="高频词（跨项目 Top 20）"
                rows={topWords}
                projects={data}
                note="计数来自各项目自己的高频词表；“—”表示该词未进入该项目的前列，并非没有使用。"
              />
              {topPunctuation.length > 0 && (
                <UnionList
                  title="高频标点（跨项目 Top 12）"
                  rows={topPunctuation}
                  projects={data}
                  note="标点已从词频中分出单独统计；“—”表示该项目未报告此标点。"
                />
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}

function UnionList({
  title,
  note,
  rows,
  projects,
}: {
  title: string;
  note: string;
  rows: UnionRow[];
  projects: ProjectAnalysis[];
}) {
  return (
    <section>
      <h3 className="text-sm font-medium text-text-muted mb-2">{title}</h3>
      <div className="space-y-1">
        {rows.map((row) => (
          <div
            key={row.label}
            className="flex items-center gap-3 text-xs px-3 py-1.5 bg-surface-alt rounded"
          >
            <span className="w-32 shrink-0 truncate">{row.label}</span>
            {projects.map((a) => (
              <span key={a.project_id} className="text-text-muted">
                {a.name}:{" "}
                {row.perProject.has(a.project_id)
                  ? formatInt(row.perProject.get(a.project_id)!)
                  : "—"}
              </span>
            ))}
          </div>
        ))}
      </div>
      <p className="text-xs text-text-muted mt-2">{note}</p>
    </section>
  );
}

export default Compare;

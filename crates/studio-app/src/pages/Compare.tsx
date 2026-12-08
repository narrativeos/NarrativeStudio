import { useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "../lib/api";
import { downloadText } from "../lib/download";
import { save } from "@tauri-apps/plugin-dialog";
import { entityTotal, formatFixed, formatInt, formatPercent, wordsMeasured } from "../lib/format";
import { unionCounts, radarSeries, seriesColor, normalizeCurve, type UnionRow } from "../lib/compare";
import { ScalesIcon } from "../components/Icon";
import RadarChart from "../components/charts/RadarChart";
import LineChart from "../components/charts/LineChart";
import type {
  AiAnalysis,
  AiTask,
  ProjectAnalysis,
  ProjectAnalysisOutcome,
} from "../types";

interface CompareProps {
  selection: Set<string>;
}

/** One metric row: the exact number, and a `num` to scale its bar by. A
 *  null `num` marks a gap in the input (“未测量”) — no bar, no comparison. */
type Metric = {
  label: string;
  value: (a: ProjectAnalysis) => string;
  num: (a: ProjectAnalysis) => number | null;
};

/** Every date marker the timeline found, however exact — the denominator
 *  the vague share and the span's “measured at all” both divide by. */
function timeMarkers(a: ProjectAnalysis): number {
  return (
    a.timeline.absolute_count + a.timeline.partial_count + a.timeline.relative_count + a.timeline.vague_count
  );
}

/** The candidate shape the landmarks fit best, named with its fit in words.
 *  “未测量” when the document was too flat or too short for matching. */
function bestStructureModel(a: ProjectAnalysis): string {
  const ms = a.structure.models;
  if (ms.length === 0) return "未测量";
  const best = ms.reduce((b, m) =>
    m.missing < b.missing ||
    (m.missing === b.missing &&
      (m.displaced < b.displaced || (m.displaced === b.displaced && m.found > b.found)))
      ? m
      : b
  );
  return `${best.model}（${best.fit}）`;
}

/** One AI dimension of the comparison: each book's cached description beside
 *  the others'. Nothing here asks a model anything — the texts come from each
 *  book's own cache — and the note says so in the reader's language. A book
 *  that never generated shows 未生成; a skipped book names why, so 「还没写」
 *  and 「写不了」 don't read the same. */
function AiCompareSection({
  title,
  data,
  taskOf,
}: {
  title: string;
  data: ProjectAnalysis[];
  taskOf: (a: ProjectAnalysis) => AiTask | null;
}) {
  return (
    <section className="p-4 bg-surface-alt rounded-lg border border-line">
      <h3 className="text-sm font-medium text-text-muted mb-3">
        {title}
        <span className="ml-2 px-2 py-0.5 rounded border border-accent/40 bg-accent-soft text-accent text-xs font-normal align-middle">
          AI 生成，非测量
        </span>
      </h3>
      <div className="flex flex-wrap gap-4">
        {data.map((a, i) => {
          const task = taskOf(a);
          return (
            <div
              key={a.project_id}
              className="min-w-[18rem] flex-1 rounded border border-line/60 bg-surface p-3"
            >
              <div className="flex items-center gap-2 mb-2 text-sm">
                <span
                  className="h-2.5 w-2.5 shrink-0 rounded-full"
                  style={{ background: seriesColor(i) }}
                />
                <span className="truncate">{a.name}</span>
              </div>
              {task?.status === "ok" ? (
                <>
                  <p className="text-sm whitespace-pre-wrap leading-relaxed">{task.text}</p>
                  <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-text-muted">
                    <span className="font-mono">{task.model}</span>
                    <span aria-hidden>·</span>
                    <span>{new Date(task.generated_at).toLocaleString()}</span>
                  </div>
                </>
              ) : task?.status === "skipped" ? (
                <p className="text-sm text-text-muted">未生成：{task.reason}</p>
              ) : (
                <p className="text-sm text-text-muted">未生成</p>
              )}
            </div>
          );
        })}
      </div>
      <p className="text-xs text-text-muted mt-3 pt-2 border-t border-line/60">
        描述是 AI 读稿写的，不参与评分与清单；这一页只读各本书已生成的描述，不会把稿子发给任何端点。某本书还没生成过，就显示「未生成」，去这本书的分析页可以生成。
      </p>
    </section>
  );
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
  const [exporting, setExporting] = useState(false);
  const [exportMsg, setExportMsg] = useState<string | null>(null);
  // Each book's three cached AI descriptions, read once per finished run
  // through get_ai_analysis — cache-read only: 对比绝不出网. A book with no
  // generated descriptions (or a failed read) maps to null and renders 未生成.
  const [aiBundles, setAiBundles] = useState<Record<string, AiAnalysis | null>>({});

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

  /**
   * Export the comparison, the same two steps as the analysis report:
   * generate first, then ask where to save — a cancelled dialog costs
   * nothing, and the file is rendered by the same code path that produced
   * what is on screen. The projects are the run's, not the current
   * selection's: the file matches the results being looked at, even when the
   * checkboxes have since moved on. The PDF is typeset from the same
   * Markdown by the same renderer the single-project export uses.
   */
  async function exportReport(kind: "md" | "pdf") {
    if (!run) return;
    setExporting(true);
    setExportMsg(null);
    try {
      const report = await invoke<{ title: string; markdown: string }>(
        "compare_report_generate",
        { projectIds: run.key.split(",") }
      );
      if (!isTauri()) {
        // Web 面：保存就是下载——md 直接 Blob，pdf 服务端排版。
        if (kind === "md") {
          downloadText(`${report.title}.md`, report.markdown, "text/markdown");
        } else {
          const res = await fetch("/api/render", {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ markdown: report.markdown, format: "pdf" }),
          });
          if (!res.ok) throw new Error(`PDF 渲染失败：HTTP ${res.status}`);
          const blob = await res.blob();
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = `${report.title}.pdf`;
          a.click();
          URL.revokeObjectURL(url);
        }
        setExportMsg("已导出到浏览器下载");
        setExporting(false);
        return;
      }
      const target = await save({
        defaultPath: `${report.title}.${kind}`,
        filters:
          kind === "md"
            ? [{ name: "Markdown", extensions: ["md"] }]
            : [{ name: "PDF", extensions: ["pdf"] }],
      });
      if (!target) {
        setExporting(false);
        return; // user cancelled the dialog
      }
      if (kind === "md") {
        await invoke("write_text_file", { path: target, contents: report.markdown });
      } else {
        await invoke("write_pdf_file", { path: target, markdown: report.markdown });
      }
      setExportMsg(`已导出：${target}`);
    } catch (e) {
      setExportMsg(`导出失败：${String(e)}`);
    } finally {
      setExporting(false);
    }
  }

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

  // Pull the three AI descriptions for the books this run actually analyzed,
  // once its results land. Silent per book: a missing row or a read failure is
  // just that book showing 未生成, never a comparison that stops working.
  useEffect(() => {
    if (!run || !result || result.id !== run.id) return;
    const ids = result.outcomes
      .filter((o) => o.analysis)
      .map((o) => o.project_id);
    let cancelled = false;
    Promise.all(
      ids.map((id) =>
        invoke<AiAnalysis>("get_ai_analysis", { projectId: id })
          .then((bundle) => [id, bundle] as const)
          .catch(() => [id, null] as const),
      ),
    ).then((pairs) => {
      if (!cancelled) setAiBundles(Object.fromEntries(pairs));
    });
    return () => {
      cancelled = true;
    };
  }, [run, result]);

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

  // Grouped by what they measure. Every row carries a `num` so its cell can
  // draw a bar against the largest value in that row: the number stays exact,
  // the bar makes the gap obvious without reading four columns.
  const groups: { title: string; items: Metric[] }[] = [
    {
      title: "体量",
      items: [
        // A text-only project has no segmentation and no entities, so these
        // are gaps in the input rather than measurements; 0 would compare as
        // a count.
        {
          label: "词数",
          value: (a) => (wordsMeasured(a.t0) ? formatInt(a.t0.word_count) : "未测量"),
          num: (a) => (wordsMeasured(a.t0) ? a.t0.word_count : null),
        },
        {
          label: "标点",
          value: (a) =>
            wordsMeasured(a.t0) ? formatInt(a.t0.punctuation_count ?? 0) : "未测量",
          num: (a) => (wordsMeasured(a.t0) ? a.t0.punctuation_count ?? 0 : null),
        },
        {
          label: "文本块",
          value: (a) => formatInt(a.t0.block_count),
          num: (a) => a.t0.block_count,
        },
        {
          label: "段落数",
          value: (a) => formatInt(a.t1.section_count),
          num: (a) => a.t1.section_count,
        },
        {
          label: "实体",
          value: (a) => (a.setting.places_measured ? formatInt(entityTotal(a.t0)) : "未测量"),
          num: (a) => (a.setting.places_measured ? entityTotal(a.t0) : null),
        },
        {
          label: "名词信号",
          value: (a) => formatInt(a.t0.noun_signal_count),
          num: (a) => a.t0.noun_signal_count,
        },
      ],
    },
    {
      title: "笔法",
      items: [
        {
          label: "平均句长",
          value: (a) => formatFixed(a.t0.avg_sentence_length),
          num: (a) => a.t0.avg_sentence_length,
        },
        // Author voice is what carries across projects: the same habits
        // whatever the story is about. None of these is a ranking.
        {
          label: "句长离散",
          value: (a) => formatFixed(a.voice.sentence_cv, 2),
          num: (a) => a.voice.sentence_cv,
        },
        {
          label: "每句子句数",
          value: (a) => formatFixed(a.voice.clauses_per_sentence, 2),
          num: (a) => a.voice.clauses_per_sentence,
        },
        {
          label: "第一人称占比",
          value: (a) => formatPercent(a.voice.pronouns.first_share),
          num: (a) => a.voice.pronouns.first_share,
        },
      ],
    },
    {
      // What the story is made of, not how it is written: the narrative
      // dimensions the engine already scores per project. These are raw
      // measurements, not the assessment's quality scores — a book can be
      // dialogue-heavy without that being good or bad.
      title: "叙事",
      items: [
        {
          label: "对话占比",
          value: (a) => formatPercent(a.dialogue.dialogue_share),
          num: (a) => a.dialogue.dialogue_share,
        },
        {
          label: "最长对话单元",
          value: (a) => formatInt(a.dialogue.longest_unit),
          num: (a) => a.dialogue.longest_unit,
        },
        {
          label: "陈词命中",
          value: (a) => formatInt(a.cliche.total_hits),
          num: (a) => a.cliche.total_hits,
        },
        {
          label: "冲突密度",
          value: (a) => formatFixed(a.conflict.density, 1),
          num: (a) => a.conflict.density,
        },
        {
          label: "张力离散",
          value: (a) => formatFixed(a.pacing.tension_stdev, 1),
          num: (a) => a.pacing.tension_stdev,
        },
        {
          label: "节奏评分",
          value: (a) => formatFixed(a.pacing.pace_score, 1),
          num: (a) => a.pacing.pace_score,
        },
        {
          label: "剧情连贯",
          value: (a) => formatFixed(a.plot.coherence_score, 1),
          num: (a) => a.plot.coherence_score,
        },
        {
          label: "场景密度",
          value: (a) => formatFixed(a.setting.env_density, 1),
          num: (a) => a.setting.env_density,
        },
        {
          label: "对话单元数",
          value: (a) => formatInt(a.dialogue.unit_count),
          num: (a) => a.dialogue.unit_count,
        },
        {
          label: "引号式对话单元",
          value: (a) => formatInt(a.dialogue.quoted_units),
          num: (a) => a.dialogue.quoted_units,
        },
        {
          label: "破折号式对话单元",
          value: (a) => formatInt(a.dialogue.dash_units),
          num: (a) => a.dialogue.dash_units,
        },
        {
          label: "平均对话单元长度",
          value: (a) => formatFixed(a.dialogue.avg_unit_chars, 1),
          num: (a) => a.dialogue.avg_unit_chars,
        },
        {
          label: "陈词短语种数",
          value: (a) => formatInt(a.cliche.distinct_phrases),
          num: (a) => a.cliche.distinct_phrases,
        },
        {
          label: "冲突总数",
          value: (a) => formatInt(a.conflict.total_hits),
          num: (a) => a.conflict.total_hits,
        },
        {
          label: "冲突峰值位置",
          value: (a) => formatPercent(a.conflict.peak_position),
          num: (a) => a.conflict.peak_position,
        },
        {
          label: "场景数",
          value: (a) => formatInt(a.setting.scene_count),
          num: (a) => a.setting.scene_count,
        },
        {
          // Recurrence needs a place vocabulary to speak over; without one
          // the count is a gap in the input, not a zero.
          label: "重复场景数",
          value: (a) => (a.setting.places_measured ? formatInt(a.setting.recurring_places) : "未测量"),
          num: (a) => (a.setting.places_measured ? a.setting.recurring_places : null),
        },
        {
          label: "未锚定场景占比",
          value: (a) => formatPercent(a.setting.unanchored_share),
          num: (a) => a.setting.unanchored_share,
        },
        {
          label: "剧情线数",
          value: (a) => formatInt(a.plot.thread_count),
          num: (a) => a.plot.thread_count,
        },
        {
          label: "剧情转折点数",
          value: (a) => formatInt(a.plot.turning_points.length),
          num: (a) => a.plot.turning_points.length,
        },
        {
          label: "直白内容命中",
          value: (a) => formatInt(a.explicit.total_hits),
          num: (a) => a.explicit.total_hits,
        },
      ],
    },
    {
      // Shape and chronology: categorical where the value is a verdict
      // rather than a count — those rows show the words, no bar.
      title: "结构与时间线",
      items: [
        {
          // Which shape the landmarks fit best: fewest missing beats, then
          // fewest displaced, then most found — the same reading the section
          // page gives its model table.
          label: "结构模型（拟合）",
          value: (a) => bestStructureModel(a),
          num: () => null,
        },
        {
          label: "结构地标数",
          value: (a) => formatInt(a.structure.landmarks.length),
          num: (a) => a.structure.landmarks.length,
        },
        {
          label: "幕数",
          value: (a) => formatInt(a.structure.acts.length),
          num: (a) => a.structure.acts.length,
        },
        {
          label: "结构转折点数",
          value: (a) => formatInt(a.structure.turn_count),
          num: (a) => a.structure.turn_count,
        },
        {
          label: "结构问题数",
          value: (a) => formatInt(a.structure.issues.length),
          num: (a) => a.structure.issues.length,
        },
        {
          label: "时间标记数",
          value: (a) => formatInt(timeMarkers(a)),
          num: (a) => timeMarkers(a),
        },
        {
          label: "模糊标记占比",
          value: (a) =>
            timeMarkers(a) === 0 ? "未测量" : formatPercent(a.timeline.vague_count / timeMarkers(a)),
          num: (a) => (timeMarkers(a) === 0 ? null : a.timeline.vague_count / timeMarkers(a)),
        },
        {
          // The span is only a measurement once at least two dates resolve;
          // below that the engine reports 0, which is a gap, not a day trip.
          label: "时间跨度（天）",
          value: (a) => (timeMarkers(a) < 2 ? "未测量" : formatInt(a.timeline.span_days)),
          num: (a) => (timeMarkers(a) < 2 ? null : a.timeline.span_days),
        },
        {
          label: "时间倒叙次数",
          value: (a) => formatInt(a.timeline.backsteps.length),
          num: (a) => a.timeline.backsteps.length,
        },
        {
          label: "时间跳跃次数",
          value: (a) => formatInt(a.timeline.jumps.length),
          num: (a) => a.timeline.jumps.length,
        },
      ],
    },
  ];

  // The two curves worth overlaying: tension and dialogue share, both defined
  // per segment on a shared vertical scale. Books cut their segments
  // differently, so each curve is re-spaced onto the progress axis before the
  // lines go into one chart — segment numbers would compare different places.
  const tensionCurves = useMemo(
    () =>
      (data ?? []).map((a, i) => ({
        name: a.name,
        color: seriesColor(i),
        points: normalizeCurve(
          a.pacing.points.map((p) => ({
            char_count: p.char_count,
            label: p.section,
            value: p.tension / 100,
          }))
        ),
      })),
    [data]
  );
  const dialogueCurves = useMemo(
    () =>
      (data ?? []).map((a, i) => ({
        name: a.name,
        color: seriesColor(i),
        points: normalizeCurve(
          a.dialogue.points.map((p) => ({
            char_count: p.char_count,
            label: p.section,
            value: p.share,
          }))
        ),
      })),
    [data]
  );
  const conflictCurves = useMemo(
    () =>
      (data ?? []).map((a, i) => ({
        name: a.name,
        color: seriesColor(i),
        points: normalizeCurve(
          a.conflict.points.map((p) => ({
            char_count: p.char_count,
            label: p.section,
            value: p.intensity / 100,
          }))
        ),
      })),
    [data]
  );

  // Word lists already had their union tables; these are the same idea over
  // the other vocabularies the engine reports — themes named by their busiest
  // term, cliche phrases, explicit terms. Between two versions of one book
  // these tables are the point of the exercise: a theme that gained mentions,
  // a phrase one version pruned, both read as a row.
  const themes = useMemo(
    () =>
      unionCounts(
        (data ?? []).map((a) => ({
          projectId: a.project_id,
          counts: a.theme.themes.map((t) => [t.term, t.mentions] as [string, number]),
        })),
        15
      ),
    [data]
  );
  const clichePhrases = useMemo(
    () =>
      unionCounts(
        (data ?? []).map((a) => ({
          projectId: a.project_id,
          counts: a.cliche.phrases.map((p) => [p.phrase, p.count] as [string, number]),
        })),
        12
      ),
    [data]
  );
  const explicitTerms = useMemo(
    () =>
      unionCounts(
        (data ?? []).map((a) => ({
          projectId: a.project_id,
          counts: a.explicit.terms.map((t) => [t.term, t.count] as [string, number]),
        })),
        12
      ),
    [data]
  );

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

  const radar = useMemo(() => radarSeries(data ?? []), [data]);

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
        <div className="flex items-center gap-2">
          {data && data.length >= 2 && (
            <>
              <button
                onClick={() => exportReport("md")}
                disabled={exporting}
                className="px-4 py-2 bg-surface-alt text-text rounded-md border border-line hover:bg-fill transition-colors disabled:opacity-50"
              >
                {exporting ? "导出中…" : "导出报告"}
              </button>
              <button
                onClick={() => exportReport("pdf")}
                disabled={exporting}
                className="px-4 py-2 bg-surface-alt text-text rounded-md border border-line hover:bg-fill transition-colors disabled:opacity-50"
              >
                {exporting ? "导出中…" : "导出 PDF"}
              </button>
            </>
          )}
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
      </div>

      {exportMsg && <div className="text-xs text-text-muted mb-4">{exportMsg}</div>}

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
              {/* Assessment first: it is the one number that already folds
                  the dimensions together, and the overlaid radar turns those
                  dimensions into a shape two books can be read in one glance. */}
              <section className="p-4 bg-surface-alt rounded-lg border border-line">
                <h3 className="text-sm font-medium text-text-muted mb-3">综合评估</h3>
                <div className="flex flex-wrap items-center gap-8">
                  <div className="space-y-2 min-w-[12rem]">
                    {data.map((a, i) => (
                      <div key={a.project_id} className="flex items-center gap-2 text-sm">
                        <span
                          className="h-2.5 w-2.5 shrink-0 rounded-full"
                          style={{ background: seriesColor(i) }}
                        />
                        <span className="truncate max-w-[12rem]">{a.name}</span>
                        <span
                          className="ml-auto pl-4 text-xl font-semibold tabular-nums"
                          style={{ color: seriesColor(i) }}
                        >
                          {formatFixed(a.assessment.overall, 1)}
                        </span>
                      </div>
                    ))}
                  </div>
                  <RadarChart
                    dimensions={data[0].assessment.dimensions}
                    series={radar.series}
                  />
                </div>
              </section>

              <section>
                <h3 className="text-sm font-medium text-text-muted mb-2">核心指标</h3>
                <div className="overflow-x-auto bg-surface-alt rounded-lg border border-line">
                  <table className="w-full text-sm border-collapse">
                    <thead>
                      <tr>
                        <th className="text-left px-3 py-2 text-text-muted font-medium border-b border-line">
                          指标
                        </th>
                        {data.map((a, i) => (
                          <th
                            key={a.project_id}
                            className="text-right px-3 py-2 font-medium border-b border-line"
                          >
                            <span className="inline-flex items-center justify-end gap-1.5">
                              <span
                                className="h-2 w-2 shrink-0 rounded-full"
                                style={{ background: seriesColor(i) }}
                              />
                              <span className="truncate max-w-[10rem]">{a.name}</span>
                            </span>
                          </th>
                        ))}
                      </tr>
                    </thead>
                    <tbody>
                      {groups.flatMap((g) => [
                        <tr key={`group-${g.title}`}>
                          <td
                            colSpan={data.length + 1}
                            className="px-3 pt-3 pb-1 text-[11px] uppercase tracking-wide text-text-muted border-b border-line/50"
                          >
                            {g.title}
                          </td>
                        </tr>,
                        ...g.items.map((m) => {
                          const vals = data.map((a) => m.num(a));
                          const rowMax = Math.max(0, ...vals.map((v) => v ?? 0));
                          return (
                            <tr key={m.label}>
                              <td className="px-3 py-1.5 text-text-muted border-b border-line/50">
                                {m.label}
                              </td>
                              {data.map((a, i) => {
                                const v = vals[i];
                                return (
                                  <td
                                    key={a.project_id}
                                    className="px-3 py-1.5 text-right border-b border-line/50 tabular-nums"
                                  >
                                    {m.value(a)}
                                    {v !== null && rowMax > 0 && (
                                      <div className="mt-1 ml-auto h-1 w-full max-w-[8rem] rounded bg-fill-soft/60 overflow-hidden">
                                        <div
                                          className="h-full rounded"
                                          style={{
                                            width: `${(v / rowMax) * 100}%`,
                                            background: seriesColor(i),
                                          }}
                                        />
                                      </div>
                                    )}
                                  </td>
                                );
                              })}
                            </tr>
                          );
                        }),
                      ])}
                    </tbody>
                  </table>
                </div>
              </section>

              <section className="p-4 bg-surface-alt rounded-lg border border-line">
                <h3 className="text-sm font-medium text-text-muted mb-3">曲线对比</h3>
                <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
                  <div>
                    <h4 className="text-xs text-text-secondary mb-1">张力曲线</h4>
                    <LineChart series={tensionCurves} label="张力" />
                  </div>
                  <div>
                    <h4 className="text-xs text-text-secondary mb-1">对话占比曲线</h4>
                    <LineChart series={dialogueCurves} label="对话占比" />
                  </div>
                  <div>
                    <h4 className="text-xs text-text-secondary mb-1">冲突强度曲线</h4>
                    <LineChart series={conflictCurves} label="冲突强度" />
                  </div>
                </div>
                <p className="text-xs text-text-muted mt-3">
                  横轴为全书篇幅进度：各项目的分段不同，曲线按字符进度重新对齐后再叠加，同一竖线读到的是同一进度处的取值。
                </p>
              </section>

              {/* 文风 / 弧线 / 主题（AI）side by side: two books' descriptions
                  read next to each other is the point of these sections.
                  Nothing here asks a model anything — the texts come from each
                  book's own cache — and the note says so in the reader's
                  language. */}
              <AiCompareSection
                title="AI 文风描述对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.voice_ai ?? null}
              />
              <AiCompareSection
                title="AI 叙事弧线识别对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.arc_ai ?? null}
              />
              <AiCompareSection
                title="AI 主题提取对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.theme_ai ?? null}
              />
              {/* Deep 档五维度：同样只读缓存、同样口径。没跑过 Deep 的书
                  五块都显示「未生成」——页面照实说，不折起来假装它们不存在。 */}
              <AiCompareSection
                title="AI 角色弧线对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.char_ai ?? null}
              />
              <AiCompareSection
                title="AI 冲突分析对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.conflict_ai ?? null}
              />
              <AiCompareSection
                title="AI 情节线提取对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.plotline_ai ?? null}
              />
              <AiCompareSection
                title="AI 关键建议对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.advice_ai ?? null}
              />
              <AiCompareSection
                title="AI 关注点对照"
                data={data}
                taskOf={(a) => aiBundles[a.project_id]?.concerns_ai ?? null}
              />

              <UnionBars
                title="高频词（跨项目 Top 20）"
                rows={topWords}
                projects={data}
                note="计数来自各项目自己的高频词表；“—”表示该词未进入该项目的前列，并非没有使用。条形按全表最大值等比缩放。"
              />
              {topPunctuation.length > 0 && (
                <UnionBars
                  title="高频标点（跨项目 Top 12）"
                  rows={topPunctuation}
                  projects={data}
                  note="标点已从词频中分出单独统计；“—”表示该项目未报告此标点。"
                />
              )}
              <UnionBars
                title="主题对照（按提及次数）"
                rows={themes}
                projects={data}
                note="主题以各自最活跃的词命名；“—”表示该项目未识别出此主题。同一本书的不同版本之间，这一表最能读出改动。"
              />
              {clichePhrases.length > 0 && (
                <UnionBars
                  title="陈词短语对照（跨项目 Top 12）"
                  rows={clichePhrases}
                  projects={data}
                  note="计数为该短语在全文的出现次数；“—”表示该项目未报告此短语。"
                />
              )}
              {explicitTerms.length > 0 && (
                <UnionBars
                  title="直白用语对照（跨项目 Top 12）"
                  rows={explicitTerms}
                  projects={data}
                  note="“—”表示该项目未报告此用语。"
                />
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}

/**
 * The cross-project frequency board: one row per label, one scaled bar per
 * project. Bars share a single scale (the largest count in the table), so a
 * bar half the length of another means half the count — across rows too. A
 * project that never reported the label shows “—”, not a zero-length bar:
 * these are each project's own top-N lists, and absent means “below its cut”.
 */
function UnionBars({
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
  const tableMax = Math.max(1, ...rows.map((r) => r.max));
  return (
    <section className="p-4 bg-surface-alt rounded-lg border border-line">
      <h3 className="text-sm font-medium text-text-muted mb-3">{title}</h3>
      <div className="space-y-2.5">
        {rows.map((row) => (
          <div key={row.label} className="flex items-start gap-3 text-xs">
            <span className="w-24 shrink-0 pt-1 truncate" title={row.label}>
              {row.label}
            </span>
            <div className="flex-1 space-y-1">
              {projects.map((a, i) => {
                const v = row.perProject.get(a.project_id);
                return (
                  <div key={a.project_id} className="flex items-center gap-2">
                    <span
                      className="h-2 w-2 shrink-0 rounded-full"
                      style={{ background: seriesColor(i) }}
                    />
                    {v === undefined ? (
                      <span className="text-text-muted">—</span>
                    ) : (
                      <>
                        <div className="h-2 flex-1 rounded bg-fill-soft/60 overflow-hidden">
                          <div
                            className="h-full rounded"
                            style={{
                              width: `${(v / tableMax) * 100}%`,
                              background: seriesColor(i),
                            }}
                          />
                        </div>
                        <span className="w-16 shrink-0 text-right tabular-nums text-text-muted">
                          {formatInt(v)}
                        </span>
                      </>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        ))}
      </div>
      <p className="text-xs text-text-muted mt-3">{note}</p>
    </section>
  );
}

export default Compare;

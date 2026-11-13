/** Cross-project comparison helpers for the Compare page. */

/**
 * The color a project wears everywhere in one comparison — table header dot,
 * metric bars, radar polygon, frequency bars. The palette reuses the chart
 * colors already defined in `index.css` so the comparison stays inside the
 * app's visual language; it cycles because selections are not capped.
 */
const SERIES_PALETTE = [
  "var(--color-chart)",
  "var(--color-dim-dialogue)",
  "var(--color-dim-theme)",
  "var(--color-cat-adverb)",
  "var(--color-cat-repeat)",
  "var(--color-cat-pos)",
];

export function seriesColor(index: number): string {
  return SERIES_PALETTE[index % SERIES_PALETTE.length];
}

/**
 * Re-space a segment curve onto the progress axis: each point sits at the
 * middle of its segment's share of the book, so a 60-segment book and a
 * 24-segment book describe the same 0–100% road. Segment counts differ
 * between books — and between the same book's dimensions after chunking —
 * and index-based alignment would silently compare different places.
 */
export function normalizeCurve(
  points: { char_count: number; label: string; value: number }[]
): { x: number; label: string; value: number }[] {
  const total = points.reduce((s, p) => s + p.char_count, 0);
  if (total === 0) {
    // No sizes to go by: fall back to even spacing, which says "in order"
    // without pretending to know where anything sits.
    return points.map((p, i) => ({
      x: points.length === 1 ? 0.5 : i / (points.length - 1),
      label: p.label,
      value: p.value,
    }));
  }
  let cum = 0;
  return points.map((p) => {
    const x = (cum + p.char_count / 2) / total;
    cum += p.char_count;
    return { x, label: p.label, value: p.value };
  });
}

/** One project's polygon in the overlaid assessment radar. */
export interface RadarSeries {
  name: string;
  color: string;
  scores: number[];
}

/**
 * Overlay-ready radar series for several analyses.
 *
 * The axes come from the first analysis's dimensions; every other project is
 * aligned to them by dimension `key`, so a dimension missing from one project
 * reads as 0 on that axis rather than sliding the whole polygon one axis over.
 */
export function radarSeries(
  analyses: Array<{
    name: string;
    assessment: {
      dimensions: { key: string; label: string; score: number }[];
    };
  }>
): { labels: string[]; series: RadarSeries[] } {
  const base = analyses[0]?.assessment.dimensions ?? [];
  const labels = base.map((d) => d.label);
  const series = analyses.map((a, i) => {
    const byKey = new Map(a.assessment.dimensions.map((d) => [d.key, d.score]));
    return {
      name: a.name,
      color: seriesColor(i),
      scores: base.map((d) => byKey.get(d.key) ?? 0),
    };
  });
  return { labels, series };
}

/** One row of the side-by-side frequency table: a label and the counts of
 *  the projects that reported it. A project missing from the map did not
 *  report the label at all — which is *not* the same as a zero: the lists
 *  compared are each project's top-N, so an absent project may simply rank
 *  the item below its own cut. The page renders those cells as “—”. */
export interface UnionRow {
  label: string;
  perProject: Map<string, number>;
  max: number;
}

/**
 * Union of per-project frequency lists, ordered by the largest count.
 *
 * `projects` pairs each project id with its `[label, count][]` list (a
 * top-50 table, usually). Ties on `max` fall back to the label so the order
 * is stable across runs.
 */
export function unionCounts(
  projects: Array<{ projectId: string; counts: [string, number][] }>,
  limit: number
): UnionRow[] {
  const map = new Map<string, Map<string, number>>();
  for (const { projectId, counts } of projects) {
    for (const [label, count] of counts) {
      if (!map.has(label)) map.set(label, new Map());
      map.get(label)!.set(projectId, count);
    }
  }
  return Array.from(map.entries())
    .map(([label, perProject]) => ({
      label,
      perProject,
      max: Math.max(...Array.from(perProject.values())),
    }))
    // Code-point compare, not localeCompare: the collation order of CJK
    // labels differs per runtime locale, and the table must be stable.
    .sort((a, b) => b.max - a.max || (a.label < b.label ? -1 : a.label > b.label ? 1 : 0))
    .slice(0, limit);
}

/** Cross-project comparison helpers for the Compare page. */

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

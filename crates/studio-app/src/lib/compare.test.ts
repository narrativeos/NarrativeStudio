import { describe, expect, it } from "vitest";
import { radarSeries, seriesColor, unionCounts } from "./compare";

describe("seriesColor", () => {
  it("gives distinct colors and cycles past the palette", () => {
    const first6 = Array.from({ length: 6 }, (_, i) => seriesColor(i));
    expect(new Set(first6).size).toBe(6);
    expect(seriesColor(6)).toBe(seriesColor(0));
    expect(seriesColor(7)).toBe(seriesColor(1));
  });
});

describe("radarSeries", () => {
  it("aligns every project to the first one's axes by key", () => {
    const { labels, series } = radarSeries([
      {
        name: "甲",
        assessment: {
          dimensions: [
            { key: "a", label: "冲突", score: 80 },
            { key: "b", label: "对话", score: 60 },
          ],
        },
      },
      {
        name: "乙",
        assessment: {
          // a different dimension set: a missing axis must read as 0, not
          // slide the polygon one axis over.
          dimensions: [{ key: "c", label: "场景", score: 50 }],
        },
      },
    ]);
    expect(labels).toEqual(["冲突", "对话"]);
    expect(series[0].scores).toEqual([80, 60]);
    expect(series[1].scores).toEqual([0, 0]);
    expect(series[1].color).not.toBe(series[0].color);
  });
});

describe("unionCounts", () => {
  it("unions labels across projects and keeps per-project counts", () => {
    const rows = unionCounts(
      [
        { projectId: "a", counts: [["出版", 10], ["知识", 5]] },
        { projectId: "b", counts: [["出版", 3], ["管理", 8]] },
      ],
      20
    );
    expect(rows.map((r) => r.label)).toEqual(["出版", "管理", "知识"]);
    expect(rows[0].perProject.get("a")).toBe(10);
    expect(rows[0].perProject.get("b")).toBe(3);
    expect(rows[0].max).toBe(10);
  });

  it("leaves a project absent when it never reported the label", () => {
    // The lists are top-N tables: absent means *not in this project's top
    // N*, which the page must not render as a 0.
    const rows = unionCounts(
      [
        { projectId: "a", counts: [["知识", 5]] },
        { projectId: "b", counts: [["管理", 1]] },
      ],
      20
    );
    const know = rows.find((r) => r.label === "知识")!;
    expect(know.perProject.has("b")).toBe(false);
    expect(know.perProject.get("b")).toBeUndefined();
  });

  it("orders by the largest count, then by label, and honors the limit", () => {
    const rows = unionCounts(
      [
        { projectId: "a", counts: [["乙", 4], ["甲", 4], ["丙", 9]] },
        { projectId: "b", counts: [["丁", 1]] },
      ],
      3
    );
    // 乙 (U+4E59) sorts before 甲 (U+7532) by code point when max ties.
    expect(rows.map((r) => r.label)).toEqual(["丙", "乙", "甲"]);
  });

  it("handles empty input", () => {
    expect(unionCounts([], 20)).toEqual([]);
    expect(unionCounts([{ projectId: "a", counts: [] }], 20)).toEqual([]);
  });
});

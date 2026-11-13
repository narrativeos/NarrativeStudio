import { describe, expect, it } from "vitest";
import { unionCounts } from "./compare";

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

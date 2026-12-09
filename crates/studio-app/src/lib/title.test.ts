import { describe, expect, it } from "vitest";
import { documentTitle } from "./title";

const projects = [
  { project_id: "p1", name: "出版学基础教程-合稿3.0" },
  { project_id: "p2", name: "书稿验收" },
];

describe("documentTitle", () => {
  it("首页只有基名", () => {
    expect(documentTitle({ page: "home" }, projects)).toBe("NarrativeStudio");
  });

  it("项目页点名书稿", () => {
    expect(
      documentTitle({ page: "project", id: "p2" }, projects),
    ).toBe("书稿验收 · NarrativeStudio");
  });

  it("读不到名字不猜——退回基名", () => {
    expect(
      documentTitle({ page: "project", id: "没这个id" }, projects),
    ).toBe("NarrativeStudio");
  });

  it("对比页和设置页各说各的", () => {
    expect(documentTitle({ page: "compare", ids: ["p1"] }, projects)).toBe(
      "对比 · NarrativeStudio",
    );
    expect(documentTitle({ page: "settings" }, projects)).toBe(
      "设置 · NarrativeStudio",
    );
  });
});
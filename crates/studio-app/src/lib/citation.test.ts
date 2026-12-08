// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { buildCitationSource, findTextOccurrence, splitOnCitations } from "./citation";

describe("buildCitationSource", () => {
  it("puts longer names first so they win the match", () => {
    const source = buildCitationSource(["第1章", "第1章附"]);
    const re = new RegExp(source);
    expect("第1章附".match(re)![0]).toBe("第1章附");
  });

  it("escapes regex characters in chapter names", () => {
    const source = buildCitationSource(["序(上)"]);
    const re = new RegExp(source);
    expect("见序(上)所述".match(re)?.[0]).toBe("序(上)");
  });

  it("drops empty names", () => {
    expect(buildCitationSource(["", "  ", "第2章"])).toBe("第2章");
  });
});

describe("splitOnCitations", () => {
  it("marks the cited runs and keeps order", () => {
    const parts = splitOnCitations("转折在第7章出现，收束于第9章。", "第7章|第9章");
    expect(parts).toEqual([
      { cited: false, part: "转折在" },
      { cited: true, part: "第7章" },
      { cited: false, part: "出现，收束于" },
      { cited: true, part: "第9章" },
      { cited: false, part: "。" },
    ]);
  });

  it("returns the whole text when there is nothing to cite", () => {
    expect(splitOnCitations("纯文本", "")).toEqual([{ cited: false, part: "纯文本" }]);
  });
});

describe("findTextOccurrence", () => {
  it("finds the element that prints the name", () => {
    const root = document.createElement("div");
    root.innerHTML = `<p>前言</p><table><tr><td>第7章</td></tr></table>`;
    document.body.appendChild(root);
    const hit = findTextOccurrence("第7章", root);
    expect(hit?.tagName).toBe("TD");
    expect(findTextOccurrence("第8章", root)).toBeNull();
    root.remove();
  });
});

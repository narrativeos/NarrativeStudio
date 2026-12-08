/**
 * Jumping from an AI 描述's cited chapter back to where that chapter shows up
 * in the measured tables.
 *
 * The page has anchors for its seventeen dimension sections but none per
 * chapter — a chapter name appears inside tables (landmarks, plotlines,
 * theme rows), so the honest jump target is the first place the cited name
 * occurs in the rendered text, which is exactly where its measured evidence
 * lives. When no occurrence is on the page (a chunked run that never prints
 * chapter names, say), the caller falls back to the panel's own section
 * anchor, so the click always moves somewhere meaningful rather than dying
 * silently.
 */

export function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * A regex source that matches any of the given names, longest first so a
 * longer chapter name wins over the prefix of a shorter one when both occur.
 */
export function buildCitationSource(names: string[]): string {
  const unique = [...new Set(names.filter((n) => n.trim().length > 0))];
  unique.sort((a, b) => b.length - a.length);
  return unique.map(escapeRegExp).join("|");
}

/**
 * Split text into segments marking which parts match the citation source.
 * Segments come out in order; empty ones are dropped.
 */
export function splitOnCitations(
  text: string,
  source: string,
): { cited: boolean; part: string }[] {
  if (!source) return [{ cited: false, part: text }];
  const re = new RegExp(source, "g");
  const parts: { cited: boolean; part: string }[] = [];
  let last = 0;
  for (let m = re.exec(text); m !== null; m = re.exec(text)) {
    if (m.index > last) parts.push({ cited: false, part: text.slice(last, m.index) });
    parts.push({ cited: true, part: m[0] });
    last = m.index + m[0].length;
  }
  if (last < text.length) parts.push({ cited: false, part: text.slice(last) });
  return parts;
}

/**
 * The deepest element whose text contains `needle`, or null.
 *
 * Walking text nodes and returning the closest element of the first match
 * lands on the cell or paragraph that prints the chapter name, not the whole
 * page that contains it.
 */
export function findTextOccurrence(needle: string, root: ParentNode): Element | null {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    if (node.textContent?.includes(needle)) {
      // A text node inside the DOM always has a parent element.
      return node.parentElement;
    }
  }
  return null;
}

/** Scroll like the section bar does: a motion-reduced reader gets the destination, not the trip. */
export function jumpTo(el: Element, reduceMotion: boolean): void {
  el.scrollIntoView({ behavior: reduceMotion ? "auto" : "smooth", block: "start" });
}

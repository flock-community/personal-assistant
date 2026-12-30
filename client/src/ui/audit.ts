/** Where an Audit Export link points: a page, and optionally a heading on it. */
export interface AuditTarget {
  title: string;
  heading?: string;
}

/** The href prefix of a link to another Audit page, so a click can be told from an external link. */
export const AUDIT_HREF = "#audit/";

const WIKI_LINK = /\[\[([^\]]+)\]\]/g;

/** Reads the inside of `[[Page]]` or `[[Page#heading]]`. */
export function parseTarget(target: string): AuditTarget {
  const hash = target.indexOf("#");
  return hash < 0 ? { title: target } : { title: target.slice(0, hash), heading: target.slice(hash + 1) };
}

/**
 * Rewrites each `[[link]]` to a page in [titles] as a Markdown link; `[[link|text]]` reads as its text. A link to no
 * page stays as written.
 */
export function linkPages(markdown: string, titles: ReadonlySet<string>): string {
  return markdown.replace(WIKI_LINK, (link, inside: string) => {
    const bar = inside.indexOf("|");
    const target = bar < 0 ? inside : inside.slice(0, bar);
    const { title, heading } = parseTarget(target);
    if (!titles.has(title)) return link;
    const label = bar >= 0 ? inside.slice(bar + 1) : heading === undefined ? title : `${title} › ${heading}`;
    return `[${label}](${AUDIT_HREF}${encodeURIComponent(target)})`;
  });
}

import { Children, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Components } from "react-markdown";
import type { AuditPage } from "../capture/port";
import { AUDIT_HREF, linkPages, parseTarget, type AuditTarget } from "./audit";
import { BELOW_HEADER, Markdown } from "./Markdown";

/**
 * The Audit Export: every page the backend rendered, starting at the index.
 * A link opens the page it names; Back returns to the page before.
 */
export function AuditView({ pages }: { pages: [AuditPage, ...AuditPage[]] }) {
  const [history, setHistory] = useState<AuditTarget[]>([{ title: pages[0].title }]);
  const articleRef = useRef<HTMLElement>(null);
  const titles = useMemo(() => new Set(pages.map((page) => page.title)), [pages]);
  const current = history[history.length - 1] ?? { title: pages[0].title };
  const page = pages.find((candidate) => candidate.title === current.title) ?? pages[0];
  const atIndex = page === pages[0];
  /** The page Back returns to. */
  const previous = history.length > 1 ? history[history.length - 2] : undefined;

  useLayoutEffect(() => {
    const article = articleRef.current;
    if (!article) return;
    const heading = [...article.querySelectorAll("h1, h2, h3, h4, h5, h6")].find(
      (element) => element.textContent === current.heading,
    );
    (heading ?? article).scrollIntoView({ block: "start" });
  }, [current]);

  const components: Components = {
    ...BELOW_HEADER,
    // The index is a table of contents: each section a label, each entry a line, its link underlined on hover.
    ...(atIndex && {
      h2: ({ node: _, ...props }) => <h2 className="hud-label m-0 pt-3 first:pt-0" {...props} />,
      ul: ({ node: _, ...props }) => <ul className="m-0 list-none p-0" {...props} />,
      // Two lines: the title, then what the backend writes after it ("· 3 Dec · 4 messages") as a quiet line.
      li: ({ node: _, children, ...props }) => {
        const [title, ...rest] = Children.toArray(children);
        if (typeof rest[0] === "string") rest[0] = rest[0].replace(/^\s*·\s*/, "");
        return (
          <li {...props}>
            <span className="block">{title}</span>
            {rest.length > 0 && <span className="block text-xs text-muted">{rest}</span>}
          </li>
        );
      },
    }),
    a: ({ node: _, href, ...props }) =>
      href?.startsWith(AUDIT_HREF) ? (
        <a
          href={href}
          className={atIndex ? "text-ink underline decoration-muted/60 underline-offset-[3px] hover:decoration-current" : "text-accent underline"}
          onClick={(event) => {
            event.preventDefault();
            const target = parseTarget(decodeURIComponent(href.slice(AUDIT_HREF.length)));
            setHistory((earlier) => [...earlier, target]);
          }}
          {...props}
        />
      ) : (
        <a href={href} className="break-words text-accent underline" target="_blank" rel="noopener noreferrer" {...props} />
      ),
  };

  return (
    <article ref={articleRef} aria-labelledby="view-title-audit" className="page">
      <div className="view-head">
        <h2 id="view-title-audit" className="page-heading page-heading-repeat">
          Audit
        </h2>
        {previous && (
          <button
            type="button"
            onClick={() => setHistory((earlier) => earlier.slice(0, -1))}
            className="hud-button hud-button-quiet back-button min-h-9 text-sm"
          >
            Back to {previous.title === pages[0].title ? "the index" : previous.title}
          </button>
        )}
      </div>
      <p className="hud-label record-strip">{atIndex ? "Record · read only" : "Record · entry"}</p>
      <div className={`prose-hud leading-relaxed break-words text-ink ${atIndex ? "audit-index" : ""}`}>
        {/* The header's h1 already says Audit: the index's own "# Index" would be a second title. */}
        {pages.length === 1 ? (
          <p className="m-0 text-sm text-muted">Nothing recorded yet. Send a message in a Session and it shows here.</p>
        ) : (
          <Markdown text={linkPages(atIndex ? page.markdown.replace(/^# Index\n*/, "") : page.markdown, titles)} components={components} />
        )}
      </div>
    </article>
  );
}

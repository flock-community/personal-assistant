import { useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Components } from "react-markdown";
import type { AuditPage } from "../capture/port";
import { AUDIT_HREF, linkPages, parseTarget, type AuditTarget } from "./audit";
import { Markdown } from "./Markdown";

/**
 * The Audit Export: every page the backend rendered, starting at the index.
 * A link opens the page it names; Back returns to the page before.
 * onOpen hears the title of each page it shows.
 */
export function AuditView({
  pages,
  onOpen,
}: {
  pages: [AuditPage, ...AuditPage[]];
  onOpen: (title: string) => void;
}) {
  const [history, setHistory] = useState<AuditTarget[]>([{ title: pages[0].title }]);
  const articleRef = useRef<HTMLElement>(null);
  const titles = useMemo(() => new Set(pages.map((page) => page.title)), [pages]);
  const current = history[history.length - 1] ?? { title: pages[0].title };
  const page = pages.find((candidate) => candidate.title === current.title) ?? pages[0];

  useLayoutEffect(() => onOpen(page.title), [page.title, onOpen]);

  useLayoutEffect(() => {
    const article = articleRef.current;
    if (!article) return;
    const heading = [...article.querySelectorAll("h1, h2, h3, h4, h5, h6")].find(
      (element) => element.textContent === current.heading,
    );
    (heading ?? article).scrollIntoView({ block: "start" });
  }, [current]);

  const components: Components = {
    a: ({ node: _, href, ...props }) =>
      href?.startsWith(AUDIT_HREF) ? (
        <a
          href={href}
          className="text-accent underline"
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
    <article ref={articleRef} aria-label="Audit" className="mx-auto w-full max-w-[70ch] p-4">
      <button
        type="button"
        disabled={history.length === 1}
        onClick={() => setHistory((earlier) => earlier.slice(0, -1))}
        className="mb-3 rounded-md border border-line px-3 py-1 text-sm text-ink disabled:opacity-50"
      >
        Back
      </button>
      <div className="leading-relaxed break-words text-ink">
        <Markdown text={linkPages(page.markdown, titles)} components={components} />
      </div>
    </article>
  );
}

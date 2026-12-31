import type { CSSProperties } from "react";
import type { NotebookReading, NotebookPage } from "../capture/port";
import { BELOW_HEADER, Markdown } from "./Markdown";
import { mailSearchHref } from "./route";

/**
 * The pages of the Notebook view (ADR 0072). Every link in a page's text opens in a new tab; only the mail search the
 * backend sends next to a Thread page opens in place, after the page's text.
 */
export function NotebookPages({ notebook }: { notebook: NotebookReading }) {
  // The header's h1 already says Notebook: its own heading would say it twice.
  const intro = notebook.markdown.replace(/^# Notebook\n*/, "");
  if (intro.trim() === "" && notebook.pages.length === 0)
    return <p className="empty-list m-0 py-12 text-center text-muted">Nothing in the Notebook yet. Pages appear as you tell the assistant things.</p>;
  return (
    <div className="space-y-3">
      {/* With no pages, the backend's text says why (off, or nothing yet) in one quiet line. Empty text takes no room,
          so the first page starts where every view's content starts. */}
      {intro.trim() !== "" && (
        <div className={notebook.pages.length === 0 ? "text-sm text-muted" : undefined}>
          <Markdown text={intro} components={BELOW_HEADER} />
        </div>
      )}
      {notebook.pages.map((page, index) => (
        <Page
          key={index}
          page={page}
          shared={notebook.pages.some((other) => other !== page && other.title === page.title)}
        />
      ))}
    </div>
  );
}

/** What a page is, after its heading, when another page has the same title. */
const KIND_WORDS: Record<string, string> = { relation: "person", thread: "thread" };

function Page({ page, shared }: { page: NotebookPage; shared: boolean }) {
  const heading = page.markdown.startsWith("#") ? page.markdown.split("\n", 1)[0]! : undefined;
  return (
    <section
      data-kind={page.kind}
      // Drawn after the heading by CSS, so the heading's own text stays the title the address names.
      style={shared ? ({ "--kind-word": JSON.stringify(` · ${KIND_WORDS[page.kind] ?? page.kind}`) } as CSSProperties) : undefined}
      className="notebook-page space-y-1"
    >
      {heading !== undefined && <Markdown text={heading} components={BELOW_HEADER} />}
      <Markdown text={heading === undefined ? page.markdown : page.markdown.slice(heading.length)} components={BELOW_HEADER} />
      {page.mailQuery !== undefined && (
        <p className="text-sm">
          <a href={mailSearchHref(page.mailQuery)} className="hud-link">
            Search mail for {page.title}
          </a>
        </p>
      )}
    </section>
  );
}

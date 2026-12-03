import type { NotebookReading, NotebookPage } from "../capture/port";
import { Markdown } from "./Markdown";
import { mailSearchHref } from "./route";

/**
 * The pages of the Notebook view (ADR 0072). Every link in a page's text opens in a new tab; only the mail search the
 * backend sends next to a Thread page opens in place, under the page's heading.
 */
export function NotebookPages({ notebook }: { notebook: NotebookReading }) {
  return (
    <div className="space-y-3">
      <Markdown text={notebook.markdown} />
      {notebook.pages.map((page, index) => (
        <Page key={index} page={page} />
      ))}
    </div>
  );
}

function Page({ page }: { page: NotebookPage }) {
  const heading = page.markdown.startsWith("#") ? page.markdown.split("\n", 1)[0]! : undefined;
  return (
    <section data-kind={page.kind} className="space-y-3">
      {heading !== undefined && <Markdown text={heading} />}
      {page.mailQuery !== undefined && (
        <p>
          <a href={mailSearchHref(page.mailQuery)} className="hud-link">
            Search mail for {page.title}
          </a>
        </p>
      )}
      <Markdown text={heading === undefined ? page.markdown : page.markdown.slice(heading.length)} />
    </section>
  );
}

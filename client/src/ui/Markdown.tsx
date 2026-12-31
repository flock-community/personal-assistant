import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

/*
 * The text comes from the model. react-markdown renders raw HTML as text and
 * drops unsafe link protocols, so no element is created from the text itself.
 * Sizes and colours come from the surrounding theme tokens.
 */
const components: Components = {
  a: ({ node: _, ...props }) => (
    <a className="hud-link md-link break-words" {...props} target="_blank" rel="noopener noreferrer" />
  ),
  // An image is fetched on render, and the address carries whatever the model put in it (ADR 0020). Only its text stays.
  img: ({ node: _, alt }) => <span className="text-muted">{alt ? `[image: ${alt}]` : "[image]"}</span>,
  ul: ({ node: _, ...props }) => <ul className="hud-list space-y-1 pl-5" {...props} />,
  ol: ({ node: _, ...props }) => <ol className="list-decimal space-y-1 pl-6 marker:font-mono marker:text-bullet" {...props} />,
  h1: ({ node: _, ...props }) => <h1 className="md-heading text-2xl" {...props} />,
  h2: ({ node: _, ...props }) => <h2 className="md-heading text-xl" {...props} />,
  h3: ({ node: _, ...props }) => <h3 className="md-heading text-lg" {...props} />,
  h4: ({ node: _, ...props }) => <h4 className="md-heading" {...props} />,
  h5: ({ node: _, ...props }) => <h5 className="md-heading" {...props} />,
  h6: ({ node: _, ...props }) => <h6 className="md-heading" {...props} />,
  blockquote: ({ node: _, ...props }) => <blockquote className="border-l-2 border-quote pl-3 text-muted" {...props} />,
  code: ({ node: _, ...props }) => <code className="font-mono text-[0.88em] text-code" {...props} />,
  pre: ({ node: _, ...props }) => <pre className="code-block code-scroll" {...props} />,
  hr: ({ node: _, ...props }) => <hr className="border-0 border-t border-line" {...props} />,
  table: ({ node: _, ...props }) => (
    <div className="overflow-x-auto">
      <table className="border-collapse" {...props} />
    </div>
  ),
  th: ({ node: _, ...props }) => <th className="border border-line px-2 py-1 text-left font-mono text-xs tracking-[0.08em] text-accent uppercase" {...props} />,
  td: ({ node: _, ...props }) => <td className="border border-line px-2 py-1" {...props} />,
};

/** For a page under the Header, whose h1 already names the view: a `#` heading in the text renders as an h2. */
export const BELOW_HEADER: Components = {
  h1: ({ node: _, ...props }) => <h2 className="md-heading text-xl" {...props} />,
  // The entries of a page (an Audit page's messages, a Notebook page) read smaller than the page's own heading.
  h2: ({ node: _, ...props }) => <h2 className="md-heading text-base" {...props} />,
  h3: ({ node: _, ...props }) => <h3 className="md-heading text-base" {...props} />,
};

/**
 * For the answer of a Chore only (ADR 0100): the program wrote its links and escaped every word of the model and of the
 * sources, so an address of the client in it opens the mail in place. Any other text keeps the links above.
 */
export const CHORE_ANSWER: Components = {
  a: ({ node: _, ...props }) =>
    props.href?.startsWith("#/mail/") ? (
      <a className="hud-link md-link break-words" {...props} />
    ) : (
      <a className="hud-link md-link break-words" {...props} target="_blank" rel="noopener noreferrer" />
    ),
};

/** [overrides] replaces the rendering of the elements it names, for example links that open a page in place. */
export function Markdown({ text, components: overrides }: { text: string; components?: Components }) {
  return (
    <div className="space-y-3">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={{ ...components, ...overrides }}>
        {text}
      </ReactMarkdown>
    </div>
  );
}

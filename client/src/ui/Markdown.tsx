import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

/*
 * The text comes from the model. react-markdown renders raw HTML as text and
 * drops unsafe link protocols, so no element is created from the text itself.
 * Sizes and colours come from the surrounding theme tokens.
 */
const components: Components = {
  a: ({ node: _, ...props }) => (
    <a className="break-words text-accent underline" {...props} target="_blank" rel="noopener noreferrer" />
  ),
  // An image is fetched on render, and the address carries whatever the model put in it (ADR 0020). Only its text stays.
  img: ({ node: _, alt }) => <span className="text-muted">{alt ? `[image: ${alt}]` : "[image]"}</span>,
  ul: ({ node: _, ...props }) => <ul className="list-disc space-y-1 pl-5" {...props} />,
  ol: ({ node: _, ...props }) => <ol className="list-decimal space-y-1 pl-5" {...props} />,
  h1: ({ node: _, ...props }) => <h1 className="text-xl font-bold" {...props} />,
  h2: ({ node: _, ...props }) => <h2 className="text-lg font-bold" {...props} />,
  h3: ({ node: _, ...props }) => <h3 className="font-bold" {...props} />,
  h4: ({ node: _, ...props }) => <h4 className="font-bold" {...props} />,
  h5: ({ node: _, ...props }) => <h5 className="font-bold" {...props} />,
  h6: ({ node: _, ...props }) => <h6 className="font-bold" {...props} />,
  blockquote: ({ node: _, ...props }) => <blockquote className="border-l-2 border-line pl-3 text-muted" {...props} />,
  code: ({ node: _, ...props }) => <code className="font-mono text-[0.9em]" {...props} />,
  pre: ({ node: _, ...props }) => <pre className="overflow-x-auto rounded-sm bg-crust p-2" {...props} />,
  hr: ({ node: _, ...props }) => <hr className="border-line" {...props} />,
  table: ({ node: _, ...props }) => (
    <div className="overflow-x-auto">
      <table className="border-collapse" {...props} />
    </div>
  ),
  th: ({ node: _, ...props }) => <th className="border border-line px-2 py-1 text-left" {...props} />,
  td: ({ node: _, ...props }) => <td className="border border-line px-2 py-1" {...props} />,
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

import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SuggestionsView } from "./SuggestionsView";

const never = () => new Promise<never>(() => undefined);

describe("SuggestionsView", () => {
  it("is a labelled page with a Run now button while it loads", () => {
    const html = renderToStaticMarkup(
      <SuggestionsView onList={never} onStatus={never} onAnswer={never} onRun={never} onCount={() => undefined} />,
    );

    expect(html).toContain('aria-label="Suggestions"');
    expect(html).toContain("Run now");
    expect(html).toContain("Loading…");
  });
});

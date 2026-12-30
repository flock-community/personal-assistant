import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { MailSearchLink } from "./RelationsView";

describe("MailSearchLink", () => {
  it("opens the person's mail and says, behind an (i), that the search also finds mail whose sender was not confirmed", () => {
    const html = renderToStaticMarkup(<MailSearchLink name="Alice" query="from:a@example.com OR to:a@example.com" />);

    expect(html).toContain('<a href="#/mail?q=from%3Aa%40example.com%20OR%20to%3Aa%40example.com" aria-label="Mail with Alice" class="hud-button">Mail</a>');
    expect(html).toMatch(/<button type="button" aria-expanded="false" aria-controls="[^"]+" aria-label="About the mail with Alice" class="hud-dot">/);
    expect(html).toContain(
      "The search finds mail from or to this address in the mail account the Mail tab shows, also mail whose sender was not confirmed. Opening a mail shows whether its sender was confirmed.",
    );
  });
});

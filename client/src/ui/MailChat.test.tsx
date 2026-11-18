import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { AttachedMail, UseAsDraft } from "./MailChat";

const unused = async () => undefined;
const noDraft = async () => false;

describe("AttachedMail", () => {
  it("offers to remove the attached mail", () => {
    const html = renderToStaticMarkup(<AttachedMail mailId="m1" onRemove={unused} />);

    expect(html).toMatch(/<button[^>]*>Remove mail from this chat<\/button>/);
    expect(html).not.toContain("was removed");
  });

  it("asks first, and says that replies that quoted the mail stay", () => {
    const html = renderToStaticMarkup(<AttachedMail mailId="m1" onRemove={unused} confirming />);

    expect(html).toContain('aria-label="Confirm remove"');
    expect(html).toContain("The mail is removed from this chat. Replies that quoted it stay.");
    expect(html).toMatch(/<button[^>]*>Remove<\/button><button[^>]*>Cancel<\/button>/);
  });

  it("says the mail was removed, with nothing to press, after a remove", () => {
    const html = renderToStaticMarkup(<AttachedMail onRemove={unused} />);

    expect(html).toBe('<p class="m-0 text-sm text-muted">The mail was removed from this chat.</p>');
  });
});

describe("UseAsDraft", () => {
  it("offers the reply as the draft", () => {
    const html = renderToStaticMarkup(<UseAsDraft hasDraft={noDraft} onSave={unused} />);

    expect(html).toMatch(/<button[^>]*>Use as draft<\/button>/);
    expect(html).not.toContain("Replace");
  });

  it("asks before it replaces a saved draft", () => {
    const html = renderToStaticMarkup(<UseAsDraft hasDraft={noDraft} onSave={unused} initial="confirm" />);

    expect(html).toContain("Replace the saved draft?");
    expect(html).toMatch(/<button[^>]*>Replace<\/button><button[^>]*>Cancel<\/button>/);
    expect(html).not.toContain("Use as draft");
  });

  it("says when the reply was saved, and why it was not", () => {
    expect(renderToStaticMarkup(<UseAsDraft hasDraft={noDraft} onSave={unused} initial="saved" />)).toContain("Saved as the draft of the mail.");
    const failed = renderToStaticMarkup(<UseAsDraft hasDraft={noDraft} onSave={unused} initial={{ failed: "Gmail did not answer." }} />);
    expect(failed).toContain('<p role="alert" class="m-0 text-sm text-danger">Gmail did not answer.</p>');
  });
});

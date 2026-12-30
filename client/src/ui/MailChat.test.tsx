import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { AttachedMail, ReplyLinks, UseAsDraft } from "./MailChat";

const unused = async () => undefined;
const noDraft = async () => false;

describe("AttachedMail", () => {
  it("offers to remove the attached mail", () => {
    const html = renderToStaticMarkup(<AttachedMail mailId="m1" onRemove={unused} />);

    expect(html).toMatch(/<button[^>]*>Remove mail from this chat<\/button>/);
    expect(html).not.toContain("was removed");
  });

  it("links to the attached mail in the Mail tab, and not after a remove", () => {
    const html = renderToStaticMarkup(<AttachedMail mailId="m1" onRemove={unused} />);

    expect(html).toMatch(/<a href="#\/mail\/m1"[^>]*>Open the mail<\/a>/);
    expect(renderToStaticMarkup(<AttachedMail onRemove={unused} />)).not.toContain("<a");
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

describe("ReplyLinks", () => {
  it("links each task and mail of a reply to its route, named by kind and title", () => {
    const html = renderToStaticMarkup(
      <ReplyLinks
        links={[
          { kind: "TASK", id: "t1", title: "Report" },
          { kind: "MAIL", id: "m1", title: "Invoice" },
        ]}
      />,
    );

    expect(html).toContain('<ul aria-label="Links"');
    expect(html).toMatch(/<a href="#\/tasks\/t1"[^>]*>.*Task.*Report<\/a>/);
    expect(html).toMatch(/<a href="#\/mail\/m1"[^>]*>.*Mail.*Invoice<\/a>/);
  });

  it("names a mail without a subject", () => {
    const html = renderToStaticMarkup(<ReplyLinks links={[{ kind: "MAIL", id: "m1", title: " " }]} />);

    expect(html).toContain("(no subject)");
  });

  const tasks = (count: number) => Array.from({ length: count }, (_, at) => ({ kind: "TASK" as const, id: `t${at + 1}`, title: `Task ${at + 1}` }));

  it("shows the first 5 links of a longer list and a button that shows all of them", () => {
    const html = renderToStaticMarkup(<ReplyLinks links={tasks(7)} />);

    expect(html.match(/<a /g)).toHaveLength(5);
    expect(html).toContain("#/tasks/t5");
    expect(html).not.toContain("#/tasks/t6");
    expect(html).toMatch(/<button[^>]*>Show all 7<\/button>/);
  });

  it("shows every link, and no button, once all are asked for or when there are 5 at most", () => {
    const all = renderToStaticMarkup(<ReplyLinks links={tasks(7)} all />);
    const five = renderToStaticMarkup(<ReplyLinks links={tasks(5)} />);

    expect(all.match(/<a /g)).toHaveLength(7);
    expect(five.match(/<a /g)).toHaveLength(5);
    expect(all + five).not.toContain("<button");
  });

  it("shows nothing for a reply without links", () => {
    expect(renderToStaticMarkup(<ReplyLinks links={[]} />)).toBe("");
  });
});

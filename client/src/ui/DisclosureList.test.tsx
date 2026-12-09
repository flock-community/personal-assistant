import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Disclosure } from "../capture/port";
import { argumentsPreview, DisclosureEntry } from "./DisclosureList";

function disclosure(connector: string, tool: string, args: string): Disclosure {
  return {
    disclosureId: "d-1",
    connector,
    tool,
    arguments: args,
    approvalId: "a-1",
    choice: "ONCE",
    disclosedAt: "2026-12-03T16:00:00Z",
  } as Disclosure;
}

const folded = /<details class="disclosure-exact[^"]*"><summary[^>]*><span[^>]*>Exactly what was sent<\/span>/;

describe("DisclosureEntry", () => {
  it("shows a set plan sent to Live as its tempo and tracks, with the exact arguments folded away", () => {
    const plan = '{"tempo":124,"tracks":[{"effects":["Glue Compressor","Reverb"],"instrument":"Drift","name":"Bass"},{"instrument":"909 Core Kit","name":"Drums"}]}';
    const html = renderToStaticMarkup(<DisclosureEntry disclosure={disclosure("ableton", "prepare", plan)} />);

    expect(html).toContain("Tempo 124 BPM");
    expect(html).toMatch(/Bass<\/span>: Drift → Glue Compressor, Reverb/);
    expect(html).toMatch(/Drums<\/span>: 909 Core Kit<\/li>/);
    expect(html).toMatch(folded);
    expect(html).not.toContain("disclosure-preview");
    expect(html).toContain("&quot;tempo&quot;: 124");
  });

  it("shows the settings of each device after its name", () => {
    const plan = '{"tracks":[{"effects":[{"name":"Reverb","settings":{"Decay Time":"2.4 s"}}],"instrument":{"name":"Drift","settings":{"Attack":"5 ms"}},"name":"Pad"}]}';
    const html = renderToStaticMarkup(<DisclosureEntry disclosure={disclosure("ableton", "prepare", plan)} />);

    expect(html).toMatch(/Pad<\/span>: Drift \(Attack 5 ms\) → Reverb \(Decay Time 2.4 s\)<\/li>/);
  });

  it("folds the arguments of any other call, with a line of them in view", () => {
    const html = renderToStaticMarkup(<DisclosureEntry disclosure={disclosure("web", "search", '{"query":"weather"}')} />);

    expect(html).toMatch(folded);
    expect(html).toContain('<span class="disclosure-preview"> query: weather</span>');
    expect(html).toContain("&quot;query&quot;: &quot;weather&quot;");
    expect(html).not.toContain("The plan sent to Live");
  });

  it("folds arguments to Live that are not a plan it can read, with a line of them in view", () => {
    const html = renderToStaticMarkup(<DisclosureEntry disclosure={disclosure("ableton", "prepare", '{"tracks":"all"}')} />);

    expect(html).toMatch(folded);
    expect(html).toContain("tracks: all");
  });
});

describe("argumentsPreview", () => {
  it("writes the fields on one line and cuts it at the limit", () => {
    expect(argumentsPreview('{"to":"a@b.example","subject":"Hi\\nthere","count":2}')).toBe("to: a@b.example · subject: Hi there · count: 2");
    expect(argumentsPreview(`{"body":"${"x".repeat(200)}"}`, 20)).toBe(`body: ${"x".repeat(13)}…`);
    expect(argumentsPreview("not json")).toBe("not json");
  });
});

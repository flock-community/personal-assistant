import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { TranscriptionView } from "../capture/port";
import { TranscriptionSection } from "./TranscriptionSection";
import { VIEW } from "./transcription.fixture";

const unused = async () => ({ ok: false as const, problem: "unused" });
const actions = { onLoad: unused, onSave: unused, onInstall: unused, onRemove: unused };

function render(view: TranscriptionView): string {
  return renderToStaticMarkup(<TranscriptionSection {...actions} initial={view} />);
}

describe("TranscriptionSection", () => {
  it("shows the switch, the chosen model, which models are on the laptop and the program", () => {
    const html = render(VIEW);

    expect(html).toMatch(/<input[^>]*role="switch"[^>]*checked=""/);
    expect(html).toMatch(/aria-pressed="true"[^>]*>[\s\S]*?Large v3 turbo/);
    expect(html).toContain("The best transcripts. On the laptop.");
    expect(html).toContain("Fast and light. Not downloaded.");
    expect(html).toContain('aria-label="Remove Large v3 turbo from the laptop"');
    expect(html).not.toContain('aria-label="Remove Small from the laptop"');
    expect(html).toContain("/opt/homebrew/bin/whisper-server");
    expect(html).not.toContain("Download ");
  });

  it("offers the install of the chosen model and says where the last install stopped", () => {
    const html = render({ ...VIEW, model: "small", install: { state: "failed", problem: "curl failed: Could not resolve host" } });

    expect(html).toMatch(/<button[^>]*>Download Small \(488 MB\)<\/button>/);
    expect(html).toMatch(/role="alert"[^>]*>The last install stopped: curl failed: Could not resolve host/);
  });

  it("keeps the install button off while an install runs, or when the laptop cannot install the program", () => {
    const running = render({ ...VIEW, model: "small", install: { state: "model", model: "small", doneBytes: 0, totalBytes: 487_601_967 } });
    expect(running).toMatch(/<button[^>]*disabled=""[^>]*>Download Small/);
    expect(running).toContain("Downloading Small: 0%");

    const cannot = render({ ...VIEW, program: undefined, installer: undefined });
    expect(cannot).toMatch(/<button[^>]*disabled=""[^>]*>Install whisper-server<\/button>/);
    expect(cannot).toContain("Install whisper.cpp yourself.");
  });

  it("shows only why the laptop does not transcribe when no server address is configured", () => {
    const html = render({ ...VIEW, server: "unconfigured" });
    expect(html).toContain("transcription.base_url is empty");
    expect(html).not.toContain('role="switch"');
    expect(html).not.toContain("Model");
  });
});

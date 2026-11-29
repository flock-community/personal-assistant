import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SessionsPanel } from "./SessionsPanel";
import type { SessionListItem } from "./sessions";

const noop = () => {};
const async = async () => undefined;

function render(onRecordVoiceNote?: () => void, voiceNotesNeedUser?: number, sessions: SessionListItem[] = []): string {
  return renderToStaticMarkup(
    <SessionsPanel
      sessions={sessions}
      waitingSessions={new Set()}
      onShowSession={noop}
      onNewSession={noop}
      onRecordVoiceNote={onRecordVoiceNote}
      voiceNotesNeedUser={voiceNotesNeedUser}
      onOpenPalette={noop}
      onSettleSession={noop}
      onToggleMail={noop}
      mailOpen={false}
      onToggleCalendar={noop}
      calendarOpen={false}
      onToggleTasks={noop}
      tasksOpen={false}
      onToggleNotebook={noop}
      notebookOpen={false}
      onToggleAudit={noop}
      auditOpen={false}
      onTogglePrivacy={noop}
      privacyOpen={false}
      onToggleErase={noop}
      eraseOpen={false}
      onStartOnboarding={noop}
      onListModels={async}
      onSwitchModel={async}
    />,
  );
}

describe("SessionsPanel", () => {
  it("puts the voice note button next to New session in the Android app", () => {
    expect(render(noop)).toMatch(/New session<\/span>(<kbd[^>]*>[^<]*<\/kbd>)?<\/button><button[^>]*aria-label="New session from a voice note"/);
  });

  it("has no voice note button elsewhere", () => {
    expect(render()).not.toContain("voice note");
  });

  it("marks the voice note button only while a voice note on the phone needs the user", () => {
    expect(render(noop)).not.toContain("you</span>");
    expect(render(noop, 0)).not.toContain("you</span>");
    expect(render(noop, 1)).toContain("1 needs you");
    expect(render(noop, 3)).toContain("3 need you");
  });

  const item = (n: number, settled: boolean, current = false): SessionListItem => ({ sessionId: `s-${n}`, label: `Session ${n}`, current, settled });

  it("counts and numbers the active Sessions only, and keeps a collapsed Settled group to its heading and the current Session", () => {
    const html = render(undefined, undefined, [item(1, false), item(2, true), item(3, true, true)]);
    expect(html).toContain("01 open");
    expect(html).toMatch(/aria-expanded="false"[^>]*><span[^>]*>Settled<\/span><span[^>]*>2<\/span>/);
    expect(html).toMatch(/Session 1<\/span><\/button><button[^>]*aria-label="Settle"/);
    expect(html).not.toContain("Session 2");
    expect(html).toContain("Session 3");
    expect(html.match(/aria-keyshortcuts="(Meta|Control)\+\d"/g)).toHaveLength(1);
  });

  it("has no Settled group while every Session is active", () => {
    expect(render(undefined, undefined, [item(1, false)])).not.toContain("Settled");
  });
});

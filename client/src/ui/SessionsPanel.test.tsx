import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SessionsPanel } from "./SessionsPanel";
import type { SessionListItem } from "./sessions";

const noop = () => {};

function render(
  onRecordVoiceNote?: () => void,
  voiceNotesNeedUser?: number,
  sessions: SessionListItem[] = [],
  views: { mailOpen?: boolean; chatShown?: boolean; closingSession?: string; featureRows?: Parameters<typeof SessionsPanel>[0]["featureRows"] } = {},
): string {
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
      mailOpen={views.mailOpen ?? false}
      onToggleCalendar={noop}
      calendarOpen={false}
      featureRows={views.featureRows}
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
      onToggleFeatures={noop}
      featuresOpen={false}
      onToggleSettings={noop}
      settingsOpen={false}
      chatShown={views.chatShown}
      closingSession={views.closingSession}
    />,
  );
}

describe("SessionsPanel", () => {
  const scheduled = (current: boolean) => [{ view: "scheduled" as const, label: "Scheduled tasks", icon: "alarm" as const, current, onClick: noop }];

  it("lists the row a Feature adds after Calendar", () => {
    expect(render()).not.toContain("Scheduled tasks");
    const html = render(undefined, undefined, [], { featureRows: scheduled(false) });
    expect(html).toMatch(/Calendar<\/span>.*?<\/button><button type="button" class="nav-row ">.*?Scheduled tasks<\/span>/);
  });

  it("marks the row a Feature adds as the page while its view is open", () => {
    expect(render(undefined, undefined, [], { featureRows: scheduled(true) })).toMatch(
      /aria-current="page"[^>]*>.*?Scheduled tasks/,
    );
  });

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
    expect(html).toContain("1 open");
    expect(html).toMatch(/aria-expanded="false"[^>]*><span[^>]*>Settled<\/span><span[^>]*>2<\/span>/);
    expect(html).toMatch(/Session 1<\/span><\/button><button[^>]*aria-label="Move to Settled: Session 1"[^>]*><svg/);
    expect(html).not.toContain("Session 2");
    expect(html).toContain("Session 3");
    // Mod+1…9 only in the desktop app: the browser keeps those keys for its tabs.
    expect(html).not.toMatch(/aria-keyshortcuts="(Meta|Control)\+\d"/);
    const desktop = { documentElement: { dataset: { desktop: "" } } };
    Object.assign(globalThis, { document: desktop });
    try {
      const marked = render(undefined, undefined, [item(1, false), item(2, true), item(3, true, true)]);
      expect(marked.match(/aria-keyshortcuts="(Meta|Control)\+\d"/g)).toHaveLength(1);
    } finally {
      Reflect.deleteProperty(globalThis, "document");
    }
  });

  it("shows the G sequence of a view row in the browser, and its Mod keys in the desktop app", () => {
    expect(render()).toMatch(/Mail<\/span><kbd[^>]*>G M<\/kbd>/);
    Object.assign(globalThis, { document: { documentElement: { dataset: { desktop: "" } } } });
    try {
      expect(render()).toMatch(/Mail<\/span><kbd[^>]*>(⇧⌘M|Ctrl\+Shift\+M)<\/kbd>/);
    } finally {
      Reflect.deleteProperty(globalThis, "document");
    }
  });

  it("marks the open view as the current page, and the current Session only while the chat shows", () => {
    const sessions = [item(1, false, true), item(2, false)];
    const chat = render(undefined, undefined, sessions);
    expect(chat).not.toContain('aria-current="page"');
    expect(chat).not.toContain("data-behind");
    const mail = render(undefined, undefined, sessions, { mailOpen: true, chatShown: false });
    expect(mail).toMatch(/aria-current="page"[^>]*>.*?Mail<\/span>/);
    expect(mail.match(/aria-current="page"/g)).toHaveLength(1);
    expect(mail).toMatch(/<li aria-current="true" data-behind=""/);
    expect(mail).not.toContain("aria-pressed");
  });

  it("lets the row of a Session being closed leave, out of reach of the keyboard", () => {
    const html = render(undefined, undefined, [item(1, false, true), item(2, false)], { closingSession: "s-2" });
    expect(html).toMatch(/<li data-closing="true" inert=""[^>]*>.*?Session 2/);
  });

  it("lets the current Session settle, or unsettle, beside its close button", () => {
    expect(render(undefined, undefined, [item(1, false, true)])).toMatch(
      /Session 1<\/span><\/button><button[^>]*aria-label="Move to Settled: Session 1"[^>]*>.*?<\/button><button[^>]*aria-label="Close session"/,
    );
    expect(render(undefined, undefined, [item(1, true, true)])).toContain('aria-label="Move out of Settled: Session 1"');
  });

  it("has no settle button on a new Session nothing has been said in", () => {
    const fresh: SessionListItem = { sessionId: "s-9", label: "New session", current: true, settled: false, fresh: true };
    expect(render(undefined, undefined, [fresh])).not.toContain("Move to Settled");
  });

  it("has no Settled group while every Session is active", () => {
    expect(render(undefined, undefined, [item(1, false)])).not.toMatch(/>Settled</);
  });
});

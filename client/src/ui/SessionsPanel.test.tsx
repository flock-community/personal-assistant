import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SessionsPanel } from "./SessionsPanel";

const noop = () => {};
const async = async () => undefined;

function render(onRecordVoiceNote?: () => void): string {
  return renderToStaticMarkup(
    <SessionsPanel
      sessions={[]}
      waitingSessions={new Set()}
      onShowSession={noop}
      onNewSession={noop}
      onRecordVoiceNote={onRecordVoiceNote}
      onOpenPalette={noop}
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
});

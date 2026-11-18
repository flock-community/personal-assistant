import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { HarnessView } from "../capture/port";
import { SettingsView } from "./SettingsView";

const view: HarnessView = {
  settings: { "inference.enable_thinking": true, "place.zone": "Europe/Amsterdam", "context.window": 16000, "connectors.gmail.enabled": true },
  defaults: { "inference.enable_thinking": false, "place.zone": "Europe/Athens", "context.window": 16000, "connectors.gmail.enabled": false },
  overridden: ["inference.enable_thinking", "place.zone", "connectors.gmail.enabled"],
  atRestart: ["place.zone", "connectors.gmail.enabled", "connectors.web_search.enabled"],
  restartPending: ["place.zone"],
  fixed: [{ key: "inference.engine", value: "omlx" }, { key: "notebook.path" }],
  secrets: [
    { name: "Model server API key", source: "OMLX_API_KEY", set: true },
    { name: "Calendar address", source: "CALENDAR_ICS_URL", set: false },
  ],
  unreachable: [],
};

const noop = async () => ({ ok: false as const, problem: "unused" });

function render(shown?: HarnessView, loadError?: string): string {
  return renderToStaticMarkup(<SettingsView view={shown} loadError={loadError} onSave={noop} onReset={noop} />);
}

describe("SettingsView", () => {
  it("groups the settings by config.toml's sections, each input labelled, with when it applies", () => {
    const html = render(view);

    expect(html).toContain("<legend class=\"page-heading\">Inference</legend>");
    expect(html).toContain("<legend class=\"settings-group-heading\">Context budgets</legend>");
    expect(html).toMatch(/<label for="([^"]+)"[^>]*>Window<\/label>[\s\S]*?id="\1"[^>]*type="number"[^>]*value="16000"/);
    expect(html).toMatch(/role="switch"[^>]*checked=""/);
    expect(html).toMatch(/data-key="place.zone"[\s\S]*?settings-badge-restart/);
    expect(html).toContain("Saved; applies when the backend restarts.");
    expect(html).toContain("Default Off.");
  });

  it("keeps the tuning knobs under one closed Advanced settings, by section, and no empty section on top", () => {
    const html = render(view);

    expect(html).toMatch(/<details class="settings-disclosure"><summary><span>Advanced settings<\/span><\/summary>/);
    expect(html).not.toContain("<legend class=\"page-heading\">Context budgets</legend>");
    const [top, advanced] = html.split("Advanced settings");
    expect(top).toContain('data-key="inference.enable_thinking"');
    expect(top).toContain('data-key="connectors.gmail.enabled"');
    expect(advanced).toMatch(/<legend class="settings-group-heading">Context budgets<\/legend>[\s\S]*data-key="context.window"/);
    expect(advanced).toContain("Context Assembly&#x27;s budgets in tokens.");
  });

  it("opens Advanced settings by itself and counts them while an advanced setting is not the default", () => {
    const html = render({ ...view, settings: { ...view.settings, "context.window": 24000 }, overridden: [...view.overridden, "context.window"] });

    expect(html).toMatch(/<details open="" class="settings-disclosure"><summary><span>Advanced settings<\/span><span class="settings-disclosure-count">· 1 changed<\/span><\/summary>/);
  });

  it("puts the fixed configuration and the secrets under one closed Diagnostics, after the settings", () => {
    const html = render(view);

    expect(html).toMatch(/<details class="settings-disclosure mt-8"><summary><span>Diagnostics<\/span>[\s\S]*aria-label="Fixed by configuration"[\s\S]*aria-label="Secrets"[\s\S]*<\/details><\/article>$/);
    expect(html.indexOf("Diagnostics")).toBeGreaterThan(html.indexOf("Reset to defaults"));
  });

  it("says when a running Connector's service does not answer", () => {
    const problem = "SearXNG is not reachable at 127.0.0.1:8888. Run `make searxng` (needs Docker or Podman running).";
    const html = render({ ...view, unreachable: [problem] });

    expect(html).toMatch(/<legend class="page-heading">Connectors<\/legend>[\s\S]*?role="alert"[^>]*>SearXNG is not reachable at 127.0.0.1:8888/);
  });

  it("leaves out a setting the backend does not send, and shows the fixed configuration read-only", () => {
    const html = render(view);

    expect(html).not.toContain('data-key="calendar.days"');
    expect(html).toContain("Inference engine");
    expect(html).toContain("omlx");
    expect(html).not.toMatch(/<input[^>]*value="omlx"/);
  });

  it("hides the prefetch's own settings while the prefetch is off and shows them when it is on", () => {
    const mail = (prefetch: boolean): HarnessView => ({
      ...view,
      settings: { ...view.settings, "mail_assist.prefetch": prefetch, "mail_assist.prefetch_every_hours": 1, "mail_assist.prefetch_max_mails": 25, "mail_assist.wake_minutes": 15 },
    });

    const off = render(mail(false));
    const on = render(mail(true));

    expect(off).toContain('data-key="mail_assist.prefetch"');
    expect(off).toContain('data-key="mail_assist.wake_minutes"');
    expect(off).not.toContain('data-key="mail_assist.prefetch_every_hours"');
    expect(off).not.toContain('data-key="mail_assist.prefetch_max_mails"');
    expect(on).toContain('data-key="mail_assist.prefetch_every_hours"');
    expect(on).toContain('data-key="mail_assist.prefetch_max_mails"');
  });

  it("says only whether each secret is set and where it comes from", () => {
    const html = render(view);

    expect(html).toMatch(/Model server API key[\s\S]*OMLX_API_KEY[\s\S]*Set <span aria-hidden="true">••••••<\/span>/);
    expect(html).toMatch(/CALENDAR_ICS_URL[\s\S]*Not set/);
    expect(html).not.toMatch(/<input[^>]*OMLX_API_KEY/);
  });

  it("says when the settings could not be read", () => {
    expect(render(undefined, "Backend unreachable. The settings could not be read.")).toContain('role="alert"');
    expect(render()).toContain("Loading settings.");
  });
});

describe("SettingsView with Rounds", () => {
  it("puts one read-only line with the brief and Run now under the Rounds settings only", () => {
    const rounds = { onStatus: async () => ({ enabled: false, quiet: false }), onRun: async () => ({ ran: false as const, skipped: "no-source" }) };
    const shown: HarnessView = { ...view, settings: { ...view.settings, "rounds.enabled": false, "rounds.sources.mail": false } };

    const html = renderToStaticMarkup(<SettingsView view={shown} onSave={noop} onReset={noop} rounds={rounds} />);

    expect(html).toMatch(/<legend class="page-heading">Rounds<\/legend>[\s\S]*data-key="rounds.sources.mail"[\s\S]*aria-label="Last round"[\s\S]*View brief[\s\S]*Run now[\s\S]*<legend class="page-heading">Connectors<\/legend>/);
    expect(html).toMatch(/aria-expanded="false"/);
    expect(renderToStaticMarkup(<SettingsView view={shown} onSave={noop} onReset={noop} />)).not.toContain("Run now");
  });
});

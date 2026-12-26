import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { HarnessView } from "../capture/port";
import type { ReactElement, ReactNode } from "react";
import type { SyncView } from "../capture/port";
import { SettingsView } from "./SettingsView";
import {
  ConnectQuestion,
  ExtensionSection,
  ExtensionSections,
  noTokenText,
  UnkeptQuestion,
} from "./ExtensionSection";

const view: HarnessView = {
  settings: {
    "inference.enable_thinking": true,
    "place.zone": "Europe/Amsterdam",
    "context.window": 16000,
    "connectors.gmail.enabled": true,
  },
  defaults: {
    "inference.enable_thinking": false,
    "place.zone": "Europe/Athens",
    "context.window": 16000,
    "connectors.gmail.enabled": false,
  },
  overridden: [
    "inference.enable_thinking",
    "place.zone",
    "connectors.gmail.enabled",
  ],
  atRestart: [
    "place.zone",
    "connectors.gmail.enabled",
    "connectors.web_search.enabled",
  ],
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
  return renderToStaticMarkup(
    <SettingsView
      view={shown}
      loadError={loadError}
      onSave={noop}
      onReset={noop}
    />,
  );
}

describe("SettingsView", () => {
  it("groups the settings by config.toml's sections, each input labelled, with when it applies", () => {
    const html = render(view);

    expect(html).toContain('<legend class="hud-label mb-2 p-0 text-accent">Inference</legend>');
    expect(html).toContain(
      '<legend class="settings-group-heading">Context budgets</legend>',
    );
    expect(html).toMatch(
      /<label for="([^"]+)"[^>]*>Window<\/label>[\s\S]*?id="\1"[^>]*type="number"[^>]*value="16000"/,
    );
    expect(html).toMatch(/role="switch"[^>]*checked=""/);
    expect(html).toMatch(/data-key="place.zone"[\s\S]*?settings-badge-restart/);
    expect(html).toContain("Saved; applies when the backend restarts.");
    expect(html).toContain("Default Off.");
  });

  it("keeps the tuning knobs under one closed Advanced settings, by section, and no empty section on top", () => {
    const html = render(view);

    expect(html).toMatch(
      /<details class="settings-disclosure"><summary><span>Advanced settings<\/span><\/summary>/,
    );
    expect(html).not.toContain(
      '<legend class="hud-label mb-2 p-0 text-accent">Context budgets</legend>',
    );
    const [top, advanced] = html.split("Advanced settings");
    expect(top).toContain('data-key="inference.enable_thinking"');
    expect(top).toContain('data-key="place.zone"');
    expect(advanced).toMatch(
      /<legend class="settings-group-heading">Context budgets<\/legend>[\s\S]*data-key="context.window"/,
    );
    expect(advanced).toContain("Context Assembly&#x27;s budgets in tokens.");
  });

  it("opens Advanced settings by itself and counts them while an advanced setting is not the default", () => {
    const html = render({
      ...view,
      settings: { ...view.settings, "context.window": 24000 },
      overridden: [...view.overridden, "context.window"],
    });

    expect(html).toMatch(
      /<details open="" class="settings-disclosure"><summary><span>Advanced settings<\/span><span class="settings-disclosure-count">· 1 changed<\/span><\/summary>/,
    );
  });

  it("puts the fixed configuration and the secrets under one closed Diagnostics, after the settings", () => {
    const html = render(view);

    expect(html).toMatch(
      /<details class="settings-disclosure mt-8"><summary><span>Diagnostics<\/span>[\s\S]*aria-label="Fixed by configuration"[\s\S]*aria-label="Secrets"[\s\S]*<\/details><\/article>$/,
    );
    expect(html.indexOf("Diagnostics")).toBeGreaterThan(
      html.indexOf("Reset to defaults"),
    );
  });

  it("leaves the Connectors, the Calendar, Mail assist, Rounds and the Vault to the Features page", () => {
    const problem =
      "SearXNG is not reachable at 127.0.0.1:8888. Run `make searxng` (needs Docker or Podman running).";
    const html = render({
      ...view,
      settings: {
        ...view.settings,
        "calendar.days": 7,
        "mail_assist.prefetch": false,
        "rounds.enabled": false,
        "vault.enabled": true,
      },
      unreachable: [problem],
    });

    for (const key of [
      "connectors.gmail.enabled",
      "calendar.days",
      "mail_assist.prefetch",
      "rounds.enabled",
      "vault.enabled",
    ]) {
      expect(html).not.toContain(`data-key="${key}"`);
    }
    expect(html).not.toContain("SearXNG is not reachable");
    expect(html).not.toContain(
      '<legend class="hud-label mb-2 p-0 text-accent">Connectors</legend>',
    );
  });

  it("leaves out a setting the backend does not send, and shows the fixed configuration read-only", () => {
    const html = render(view);

    expect(html).not.toContain('data-key="calendar.days"');
    expect(html).toContain("Inference engine");
    expect(html).toContain("omlx");
    expect(html).not.toMatch(/<input[^>]*value="omlx"/);
  });

  it("says only whether each secret is set and where it comes from", () => {
    const html = render(view);

    expect(html).toMatch(
      /Model server API key[\s\S]*OMLX_API_KEY[\s\S]*Set <span aria-hidden="true">••••••<\/span>/,
    );
    expect(html).toMatch(/CALENDAR_ICS_URL[\s\S]*Not set/);
    expect(html).not.toMatch(/<input[^>]*OMLX_API_KEY/);
  });

  it("says when the settings could not be read", () => {
    expect(
      render(undefined, "Backend unreachable. The settings could not be read."),
    ).toContain('role="alert"');
    expect(render()).toContain("Loading settings.");
  });
});

describe("the section of a task Extension", () => {
  const acme: SyncView = {
    id: "acme",
    name: "Acme",
    tokenSet: false,
    connected: false,
    changesApproved: false,
    deletesWaiting: 0,
    intervalMinutes: 5,
    keepAll: false,
    keptIds: [],
    running: false,
    projects: [],
  };
  const unused = async () => ({ ok: false as const, problem: "unused" });
  const actions = {
    onLoad: unused,
    onConnect: unused,
    onDisconnect: unused,
    onSave: unused,
    onRunNow: unused,
    onSetToken: unused,
    onRemoveToken: unused,
  };
  const listing = {
    onList: async () => ({ ok: true as const, value: [] as SyncView[] }),
    onConnect: unused,
    onDisconnect: unused,
    onSave: unused,
    onRunNow: unused,
    onSetToken: unused,
    onRemoveToken: unused,
  };

  it("with no token asks for one in a password field and has no Connect button", () => {
    const html = renderToStaticMarkup(
      <ExtensionSection {...actions} initial={acme} />,
    );

    expect(html).toContain(
      "Acme needs a token. The token is stored in the assistant&#x27;s database and is not shown again.",
    );
    expect(html).toContain(noTokenText(acme).replace("'", "&#x27;"));
    expect(html).toMatch(
      /<label[^>]*>API token<\/label><input[^>]*type="password"[^>]*autoComplete="new-password"/,
    );
    expect(html).toContain(">Save token</button>");
    expect(html).not.toContain("Connect");
    expect(html).not.toContain("Remove token");
  });

  it("sends the user to the Features page for one that needs an account, and has no token field", () => {
    for (const connected of [false, true]) {
      const html = renderToStaticMarkup(
        <ExtensionSection {...actions} initial={{ ...acme, needsAccount: true, connected }} />,
      );
      expect(html).not.toContain('type="password"');
      if (!connected) expect(html).toContain("Set it up on the Features page.");
    }
  });

  it("with a token offers Connect, and once connected shows the projects, the interval and the buttons", () => {
    const offered = renderToStaticMarkup(
      <ExtensionSection {...actions} initial={{ ...acme, tokenSet: true }} />,
    );
    expect(offered).toContain("Connect Acme");
    expect(offered).toContain(">Remove token</button>");
    expect(offered).not.toContain('type="password"');

    const html = renderToStaticMarkup(
      <ExtensionSection
        {...actions}
        initial={{
          ...acme,
          tokenSet: true,
          connected: true,
          changesApproved: true,
          deletesWaiting: 3,
          keptIds: ["a"],
          projects: [{ projectId: "a", name: "Shopping List", chosen: true }],
        }}
      />,
    );

    expect(html).toContain("No projects");
    expect(html).toMatch(/type="checkbox"[^>]*>Shopping List/);
    expect(html).toMatch(/<label[^>]*>Minutes between two Syncs<\/label>/);
    for (const name of ["Save", "Sync now", "Disconnect"])
      expect(html).toContain(`>${name}</button>`);
    expect(html).toContain("3 deleted tasks are removed at the next Sync.");
  });

  it("when connected with no token stored it shows the token field and says nothing is read", () => {
    const html = renderToStaticMarkup(
      <ExtensionSection
        {...actions}
        initial={{ ...acme, connected: true, changesApproved: true }}
      />,
    );

    expect(html).toContain('type="password"');
    expect(html).toContain("No token is stored now, so nothing is read.");
    expect(html).toContain(">Save token</button>");
  });

  it("shows one section for each task Extension listed, each with its own name", () => {
    const bolt = { ...acme, id: "bolt", name: "Bolt", tokenSet: true };

    const html = renderToStaticMarkup(
      <ExtensionSections {...listing} initial={[acme, bolt]} />,
    );

    expect(html).toContain('aria-label="Acme"');
    expect(html).toContain('aria-label="Bolt"');
    expect(html).toContain("Acme needs a token.");
    expect(html).toContain("Connect Bolt");
    expect(html).not.toContain("Connect Acme");
  });

  it("says a Sync is under way while the backend runs one", () => {
    const html = renderToStaticMarkup(
      <ExtensionSection
        {...actions}
        initial={{
          ...acme,
          tokenSet: true,
          connected: true,
          changesApproved: true,
          running: true,
        }}
      />,
    );

    expect(html).toContain("A Sync is under way.");
  });

  function buttons(
    node: ReactNode,
    found: ReactElement<{ children?: ReactNode; onClick?: () => void }>[] = [],
  ) {
    if (Array.isArray(node)) node.forEach((child) => buttons(child, found));
    else if (node && typeof node === "object" && "props" in node) {
      const element = node as ReactElement<{
        children?: ReactNode;
        onClick?: () => void;
      }>;
      if (element.type === "button") found.push(element);
      buttons(element.props.children, found);
    }
    return found;
  }

  it("Connect shows what is read and what is changed and connects only on confirm", () => {
    const calls: string[] = [];
    const question = (
      <ConnectQuestion
        name="Acme"
        intervalMinutes={10}
        onConnect={() => calls.push("connect")}
        onCancel={() => calls.push("cancel")}
      />
    );
    const html = renderToStaticMarkup(question);

    expect(html).toContain(
      "It reads: your Acme projects and all their tasks and sub-tasks, every 10 minutes. It keeps here only those of the projects you choose.",
    );
    expect(html).toContain(
      "It changes: a task you complete or reopen here is completed or reopened at Acme. The title, description and due day you change here are changed at Acme",
    );
    expect(html).toContain(
      "A task or sub-task you add to a kept project here is added at Acme, and one you delete here is deleted at Acme",
    );
    expect(html).not.toContain("nothing at Acme");
    expect(html).toContain("It sends nothing from your conversations.");
    expect(calls).toEqual([]);
    const [connect, cancel] = buttons(
      ConnectQuestion({
        name: "Acme",
        intervalMinutes: 10,
        onConnect: () => calls.push("connect"),
        onCancel: () => calls.push("cancel"),
      }),
    );
    cancel?.props.onClick?.();
    expect(calls).toEqual(["cancel"]);
    connect?.props.onClick?.();
    expect(calls).toEqual(["cancel", "connect"]);
  });

  it("a connection made under the earlier text says nothing is sent and offers to confirm the new one; a current one does not", () => {
    const connected = { ...acme, tokenSet: true, connected: true };

    const old = renderToStaticMarkup(
      <ExtensionSection
        {...actions}
        initial={{ ...connected, changesApproved: false }}
      />,
    );
    const current = renderToStaticMarkup(
      <ExtensionSection
        {...actions}
        initial={{ ...connected, changesApproved: true }}
      />,
    );

    expect(old).toContain(
      "changes you make to Acme tasks here wait and are not sent",
    );
    expect(old).toContain(
      "a task or sub-task you add to a kept project here is now added at Acme, and one you delete here is deleted at Acme",
    );
    expect(old).toContain(">Confirm what Acme changes</button>");
    expect(current).not.toContain("Confirm what Acme changes");
  });

  it("the question to confirm again carries its own button text", () => {
    const html = renderToStaticMarkup(
      <ConnectQuestion
        name="Acme"
        intervalMinutes={5}
        confirmLabel="Confirm"
        onConnect={() => {}}
        onCancel={() => {}}
      />,
    );

    expect(html).toContain(">Confirm</button>");
    expect(html).not.toContain(">Connect</button>");
  });

  it("asks what to do with the tasks of the projects it stops keeping, by name", () => {
    const html = renderToStaticMarkup(
      <UnkeptQuestion
        name="Acme"
        names={["Shopping List", "Inbox"]}
        onAnswer={() => {}}
        onCancel={() => {}}
      />,
    );

    expect(html).toContain(
      "You stop keeping Shopping List, Inbox. Acme keeps everything.",
    );
    for (const name of [
      "Keep the tasks here, not linked",
      "Remove the tasks and the project here",
      "Cancel",
    ])
      expect(html).toContain(`>${name}</button>`);
  });
});

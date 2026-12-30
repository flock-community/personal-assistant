import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { FeatureField, FeatureView } from "../capture/port";
import { FeaturesView, type FeatureActions } from "./FeaturesView";
import {
  applies,
  cannotSwitchOn,
  inputs,
  installed,
  invalid,
  refusedKey,
  sections,
  shown,
  stateWord,
  statusLine,
} from "./features";

const never = () => new Promise<never>(() => {});
const actions: FeatureActions = {
  onList: never,
  onSwitch: never,
  onSave: never,
  onSetSecret: never,
  onRemoveSecret: never,
  onAction: never,
};

function feature(patch: Partial<FeatureView>): FeatureView {
  return {
    id: "acme",
    name: "Acme Tasks",
    summary: "Keeps the tasks of the Acme projects you choose.",
    group: "CONNECTORS",
    overview: "The tasks of **Acme** show up in Tasks.",
    screenshots: [],
    surfaces: ["Linked tasks in Tasks"],
    requires: [],
    waitingFor: [],
    reach: [{ kind: "Reads", text: "Your Acme projects." }],
    crosses: true,
    appliesAtRestart: false,
    stage: "READY",
    on: false,
    confirmed: false,
    waitsForRestart: false,
    busy: false,
    fields: [],
    actions: [],
    ...patch,
  };
}

const voice = feature({
  id: "voice-notes",
  name: "Voice notes",
  group: "VOICE",
  crosses: false,
  confirmed: true,
  stage: "NOT_INSTALLED",
  on: true,
  icon: "icon.svg",
  actions: [
    {
      id: "install",
      label: "Download Large v3 turbo (1.6 GB)",
      place: "SETTINGS",
      primary: true,
      enabled: true,
    },
  ],
});

const number = (patch: Partial<FeatureField>): FeatureField => ({
  key: "interval",
  label: "Minutes between two Syncs",
  kind: "NUMBER",
  value: "5",
  values: [],
  options: [],
  min: 1,
  max: 1440,
  ...patch,
});

describe("the state of a Feature", () => {
  it("is listed under Installed only once it is installed and set up", () => {
    expect(installed(feature({}))).toBe(true);
    expect(installed(voice)).toBe(false);
    expect(installed(feature({ stage: "NOT_SET_UP" }))).toBe(false);
  });

  it("says what it waits for before what its switch says", () => {
    expect(stateWord(voice)).toBe("Not installed");
    expect(stateWord(feature({ stage: "INSTALLING" }))).toBe("Installing");
    expect(stateWord(feature({ on: true, waitingFor: ["Gmail"] }))).toBe(
      "On · waits for Gmail",
    );
    expect(stateWord(feature({ on: true, confirmed: false }))).toBe(
      "Waits for your confirmation",
    );
    expect(stateWord(feature({ on: true, confirmed: true }))).toBe("On");
    expect(stateWord(feature({ waitsForRestart: true, on: true }))).toBe(
      "On at next start",
    );
    expect(stateWord(feature({}))).toBe("Off");
  });

  it("cannot be switched on while it is not ready or what it requires is off; switching off is always possible", () => {
    expect(cannotSwitchOn(feature({ stage: "NOT_SET_UP" }))).toBe("Not set up");
    expect(cannotSwitchOn(feature({ waitingFor: ["Gmail"] }))).toBe(
      "Needs Gmail on",
    );
    expect(cannotSwitchOn(feature({}))).toBeUndefined();
    expect(
      cannotSwitchOn(feature({ on: true, waitingFor: ["Gmail"] })),
    ).toBeUndefined();
  });

  it("shows the time its status speaks of", () => {
    expect(statusLine(feature({ status: "No Sync yet." }))).toBe(
      "No Sync yet.",
    );
    expect(
      statusLine(
        feature({ status: "Last Sync", statusAt: "2026-11-19T08:00:00Z" }),
      ),
    ).toMatch(/^Last Sync: .*2026/);
  });

  it("is found by its name or its summary, in its own tab", () => {
    expect(
      shown([feature({}), voice], "installed", "acme").map((view) => view.id),
    ).toEqual(["acme"]);
    expect(shown([feature({}), voice], "installed", "voice")).toEqual([]);
    expect(
      shown([feature({}), voice], "available", "").map((view) => view.id),
    ).toEqual(["voice-notes"]);
  });
});

describe("the settings of a Feature", () => {
  it("saves only what the user changed, a multi-choice as its values", () => {
    const fields: FeatureField[] = [
      number({}),
      {
        key: "projects",
        label: "Projects",
        kind: "MULTI",
        values: ["a"],
        options: [],
      },
      {
        key: "token",
        label: "API token",
        kind: "SECRET",
        values: [],
        options: [],
      },
    ];
    expect(inputs(fields, {})).toEqual([]);
    expect(
      inputs(fields, { interval: "10", projects: ["a", "b"], token: "never" }),
    ).toEqual([
      { key: "interval", value: "10" },
      { key: "projects", values: ["a", "b"] },
    ]);
  });

  it("refuses a number outside its range before it is sent", () => {
    expect(invalid(number({}), {})).toBeUndefined();
    expect(invalid(number({}), { interval: "0" })).toBe("At least 1.");
    expect(invalid(number({}), { interval: "1.5" })).toBe("A whole number.");
    expect(invalid(number({}), { interval: "" })).toBe("A whole number.");
  });

  it("shows a field only while the field it depends on holds one of its values", () => {
    const trigger = number({ key: "trigger", kind: "CHOICE", value: "once" });
    const query = number({ key: "query", kind: "TEXT", shownWhen: { key: "trigger", values: ["mail"] } });
    expect(applies(query, [trigger, query], {})).toBe(false);
    expect(applies(query, [trigger, query], { trigger: "mail" })).toBe(true);
    expect(applies(trigger, [trigger, query], {})).toBe(true);
  });

  it("is split into parts by their headings, in order", () => {
    expect(sections(feature({}))).toEqual([undefined]);
    expect(
      sections(
        feature({
          fields: [number({ section: "Round" }), number({ key: "b", section: "Task" })],
          actions: [{ id: "run", label: "Run now", place: "SETTINGS", primary: false, enabled: true, section: "Task" }],
        }),
      ),
    ).toEqual(["Round", "Task"]);
  });

  it("names the field a refusal of the backend is about", () => {
    const view = { fields: [{ key: "interval" }] } as unknown as Parameters<
      typeof refusedKey
    >[1];
    expect(
      refusedKey("interval: A whole number of minutes from 1 to 1440.", view),
    ).toBe("interval");
    expect(refusedKey("Backend unreachable.", view)).toBeUndefined();
    expect(
      refusedKey(
        "Turn Acme Tasks off first: its next Sync would bring the copy back.",
        view,
      ),
    ).toBeUndefined();
  });
});

describe("the Features page", () => {
  it("lists the Installed Features with their switch and shows the first one with its Overview", () => {
    const html = renderToStaticMarkup(
      <FeaturesView actions={actions} initial={[feature({}), voice]} />,
    );

    expect(html).toContain('aria-label="Installed Features"');
    expect(html).toContain('role="switch" aria-label="Acme Tasks"');
    expect(html).not.toContain('aria-label="Voice notes"');
    expect(html).toContain("Sends data off this machine");
    expect(html).toContain("<strong>Acme</strong>");
    expect(html).toContain("Linked tasks in Tasks");
  });

  it("opens on Available when nothing is installed yet, with the next step of each Feature", () => {
    const html = renderToStaticMarkup(
      <FeaturesView
        actions={actions}
        initial={[voice, feature({ stage: "NOT_SET_UP" })]}
      />,
    );

    expect(html).toContain('aria-label="Available Features"');
    expect(html).toContain('aria-label="Install Voice notes"');
    expect(html).toContain('aria-label="Set up Acme Tasks"');
    expect(html).toContain('<section aria-label="Acme Tasks"');

    const alone = renderToStaticMarkup(
      <FeaturesView actions={actions} initial={[voice]} />,
    );
    expect(alone).toContain(">Download Large v3 turbo (1.6 GB)</button>");
    expect(alone).not.toContain(">Disable</button>");
  });

  it("draws the icon the build carries in the theme's colour, and no tile or initials for a Feature without one", () => {
    const html = renderToStaticMarkup(
      <FeaturesView
        actions={actions}
        initial={[voice]}
        mediaUrl={(id, name) => `/m/${id}/${name}`}
      />,
    );

    expect(html).toContain(
      "--feature-icon:url(&quot;/m/voice-notes/icon.svg&quot;)",
    );
    expect(
      renderToStaticMarkup(
        <FeaturesView actions={actions} initial={[feature({})]} />,
      ),
    ).not.toContain("feature-icon");
  });

  it("asks a Feature that is on under an earlier reach to be confirmed again", () => {
    const html = renderToStaticMarkup(
      <FeaturesView
        actions={actions}
        initial={[
          feature({
            on: true,
            confirmed: false,
            problem: "What Acme changes has grown since you turned it on.",
          }),
        ]}
      />,
    );

    expect(html).toContain(
      "What Acme changes has grown since you turned it on.",
    );
    expect(html).toContain("Confirm what Acme Tasks reaches");
  });

  it("never edits or saves a link", () => {
    const link: FeatureField = {
      key: "consent",
      label: "Give access",
      kind: "LINK",
      value: "https://accounts.example/auth",
      values: [],
      options: [],
    };
    expect(inputs([link], { consent: "https://evil.example" })).toEqual([]);
  });

  it("says a Feature waits for the one it requires", () => {
    const html = renderToStaticMarkup(
      <FeaturesView
        actions={actions}
        initial={[
          feature({ on: true, confirmed: true, waitingFor: ["Gmail"] }),
        ]}
      />,
    );

    expect(html).toContain("Requires Gmail, which is off.");
  });
});

// The Features page of the fake backend (ADR 0069): Voice notes over the fake's Whisper and Harness Settings, a task
// Extension whose token, switch and kept projects live in memory, the Vault over the fake's /vault, and the Features
// whose switch and settings are Harness Settings. Enough to click through the page with FAKE_BACKEND.

import type { FeatureField, FeatureView } from "../src/capture/port.ts";

export interface FakeSpeech {
  program: string | null;
  installed: string[];
}

export interface FakeTranscription {
  enabled?: boolean;
  model?: string;
  idleMinutes?: number;
}

export interface FakeVault {
  path: string | null;
  writableFolder: string;
  source: "SAVED" | "CONFIGURATION" | "NONE";
  available: boolean;
}

export interface FakeFeatureState {
  tasks: { tokenSet: boolean; on: boolean; kept: string[]; interval: number };
  /** The mail accounts that are not Gmail; one is `used` from the next start of the backend. No password is kept. */
  mailAccounts: { on: boolean; added: FakeMailAccount[] };
}

export interface FakeMailAccount {
  name: string;
  address: string;
  server: string;
  used: boolean;
  passwordRefused?: boolean;
}

export function createFeatureState(): FakeFeatureState {
  return {
    tasks: { tokenSet: false, on: false, kept: [], interval: 5 },
    mailAccounts: { on: true, added: [] },
  };
}

const SPEECH_MODELS = [
  { name: "small", label: "Small", bytes: 487_601_967 },
  { name: "large-v3-turbo", label: "Large v3 turbo", bytes: 1_624_555_275 },
];

function size(bytes: number): string {
  return bytes >= 1e9
    ? `${(bytes / 1e9).toFixed(1)} GB`
    : `${Math.round(bytes / 1e6)} MB`;
}

const PROJECTS = [
  { value: "a", label: "Shopping List" },
  { value: "b", label: "Inbox" },
];

function voiceNotes(
  speech: FakeSpeech,
  transcription: FakeTranscription,
): FeatureView {
  const model =
    SPEECH_MODELS.find((m) => m.name === transcription.model) ??
    SPEECH_MODELS[1]!;
  const ready =
    speech.program !== null && speech.installed.includes(model.name);
  return {
    id: "voice-notes",
    name: "Voice notes",
    summary:
      "Whisper on this laptop turns speech into text: what you say into the message box, and the voice notes from the phone.",
    group: "VOICE",
    overview:
      "Whisper runs on this laptop and turns speech into text. The audio never leaves the laptop.",
    icon: undefined,
    screenshots: [],
    surfaces: [
      "The microphone in the message box",
      "Voice notes from the phone, transcribed on the laptop",
    ],
    requires: [],
    waitingFor: [],
    reach: [
      {
        kind: "Local only",
        text: "Speech is turned into text on this laptop. The audio does not leave it.",
      },
    ],
    crosses: false,
    appliesAtRestart: false,
    stage: ready ? "READY" : "NOT_INSTALLED",
    on: transcription.enabled ?? true,
    confirmed: true,
    waitsForRestart: false,
    busy: false,
    status: transcription.enabled
      ? "Not running, so it uses no memory. It starts when there is speech to transcribe."
      : "Off. The Whisper server does not run and uses no memory.",
    fields: [
      {
        key: "model",
        label: "Model",
        kind: "CHOICE",
        value: model.name,
        values: [],
        options: SPEECH_MODELS.map((m) => ({
          value: m.name,
          label: m.label,
          meta: size(m.bytes),
          note: speech.installed.includes(m.name)
            ? "On the laptop."
            : "Not downloaded.",
        })),
      },
      {
        key: "idle_minutes",
        label: "Stop Whisper after",
        kind: "NUMBER",
        value: String(transcription.idleMinutes ?? 0),
        values: [],
        options: [],
        min: 0,
        max: 1440,
        unit: "minutes",
      },
      {
        key: "program",
        label: "whisper-server",
        kind: "FIXED",
        value:
          speech.program ?? "Not installed. Install gets it with Homebrew.",
        values: [],
        options: [],
      },
    ],
    actions: [
      ...(ready
        ? []
        : [
            {
              id: "install",
              label: `Download ${model.label} (${size(model.bytes)})`,
              place: "SETTINGS" as const,
              primary: true,
              enabled: true,
            },
          ]),
      ...SPEECH_MODELS.filter((m) => speech.installed.includes(m.name)).map(
        (m) => ({
          id: "remove-model",
          argument: m.name,
          label: `Remove ${m.label}`,
          place: "REMOVE" as const,
          primary: false,
          enabled: true,
          confirm: `Remove ${m.label} (${size(m.bytes)}) from the laptop? Download it again to use it.`,
        }),
      ),
    ],
  };
}

function tasks(state: FakeFeatureState): FeatureView {
  const { tokenSet, on, kept, interval } = state.tasks;
  const ready = tokenSet || on;
  return {
    id: "todoist",
    name: "Todoist",
    summary:
      "Keeps the tasks of the Todoist projects you choose here as Linked Tasks, and carries your changes back to Todoist.",
    group: "CONNECTORS",
    overview:
      "The tasks of the Todoist projects you choose show up in Tasks as Linked Tasks.",
    icon: undefined,
    screenshots: [],
    surfaces: ["Linked projects and tasks from Todoist in Tasks"],
    requires: [],
    waitingFor: [],
    reach: [
      {
        kind: "Reads",
        text: "Your Todoist projects and all their tasks and sub-tasks, on every Sync.",
      },
      {
        kind: "Changes",
        text: "A task you complete or reopen here is completed or reopened at Todoist.",
      },
    ],
    crosses: true,
    appliesAtRestart: false,
    stage: ready ? "READY" : "NOT_SET_UP",
    on,
    confirmed: on,
    waitsForRestart: false,
    busy: false,
    status: on ? "No Sync yet." : "Off. Nothing is read or sent.",
    fields: [
      {
        key: "token",
        label: "API token",
        kind: "SECRET",
        values: [],
        options: [],
        secretSource: tokenSet ? "STORED" : undefined,
        locked: on
          ? "Turn Todoist off before you replace or remove the token: another token can be another account."
          : undefined,
      },
      ...(ready
        ? [
            {
              key: "projects",
              label: "Projects to keep",
              kind: "MULTI" as const,
              values: kept,
              options: [
                { value: "*", label: "All projects, also new ones" },
                ...PROJECTS,
              ],
              locked: on
                ? undefined
                : "Turn Todoist on to choose what it keeps.",
            },
            {
              key: "interval",
              label: "Minutes between two Syncs",
              kind: "NUMBER" as const,
              value: String(interval),
              values: [],
              options: [],
              min: 1,
              max: 1440,
              unit: "minutes",
              locked: on
                ? undefined
                : "Turn Todoist on to choose what it keeps.",
            },
          ]
        : []),
    ],
    actions: [
      {
        id: "sync",
        label: "Sync now",
        place: "SETTINGS",
        primary: false,
        enabled: on,
      },
      {
        id: "forget",
        label: "Forget setup",
        place: "REMOVE",
        primary: false,
        enabled: ready,
        confirm:
          "Forget the setup of Todoist? It is turned off and its token is removed.",
      },
      {
        id: "remove-data",
        label: "Remove its data",
        place: "REMOVE",
        primary: false,
        enabled: !on,
        note: "Erases the copy kept here. Nothing is deleted at Todoist.",
        confirm:
          "Remove what Todoist brought in? Nothing is deleted at Todoist, which keeps everything.",
      },
    ],
  };
}

const ADD_ACCOUNT = "Add an account";

/** The other mail accounts, as the backend's own Feature describes them. */
function mailAccounts({ on, added }: FakeFeatureState["mailAccounts"]): FeatureView {
  const waiting = added.filter((account) => !account.used).map((account) => account.name);
  const refused = added.filter((account) => account.passwordRefused).map((account) => account.name);
  const waits = on && waiting.length > 0;
  const entry = (key: string, label: string, kind: "TEXT" | "PASSWORD", note: string) => ({
    key,
    label,
    kind,
    values: [],
    options: [],
    note,
    section: ADD_ACCOUNT,
  });
  return {
    id: "mail-accounts",
    name: "Other mail accounts",
    summary: "Mail accounts at other services than Gmail, over IMAP: Fastmail, iCloud, GMX and others.",
    group: "CONNECTORS",
    overview: "Read the mail of accounts at other services than Gmail in the Mail tab.",
    icon: undefined,
    screenshots: [],
    surfaces: ["The Mail tab, with a switch between the accounts", "Archive and Report spam in the Mail tab, each after an Approval for that account"],
    requires: [],
    waitingFor: [],
    reach: [
      { kind: "Reads", text: "Each account you add, at its own server." },
      { kind: "Changes", text: "Archive and spam of a mail, each with your Approval. It cannot send or delete a mail." },
      { kind: "Does not do", text: "No background reading, no labels and no sender check." },
    ],
    crosses: true,
    appliesAtRestart: false,
    stage: added.length > 0 ? "READY" : "NOT_SET_UP",
    on,
    confirmed: true,
    waitsForRestart: waits,
    busy: false,
    status:
      added.length === 0
        ? "Add an account under Settings. The Overview says how for the common services."
        : waits
          ? `Restart the backend to use ${waiting.join(", ")}.`
          : undefined,
    problem: refused.length > 0 ? `The mail server no longer takes the password of ${refused.join(", ")}. Enter the new one under Settings.` : undefined,
    fields: [
      ...added.map(({ name, address, server, used, passwordRefused }) => ({
        key: `account-${name}`,
        label: "Address",
        kind: "FIXED" as const,
        value: address,
        values: [],
        options: [],
        note: passwordRefused ? `At ${server}. The server no longer takes its password. Enter the new one below, with this name, address and server.` : used ? `At ${server}.` : `At ${server}. Used from the next start of the backend.`,
        section: name,
      })),
      entry("name", "Short name", "TEXT", "1 to 12 lowercase letters or digits, such as work. It is what the Mail tab shows. To replace the password of an account you have, enter its name, address and server again with the new password."),
      entry("address", "Mail address", "TEXT", "The address you sign in with at the service."),
      entry("server", "IMAP server", "TEXT", "Such as imap.fastmail.com. The Overview lists the servers of the common services."),
      entry(
        "password",
        "Password",
        "PASSWORD",
        "An app password if the service has them. Save tries it at the server, which can take half a minute, and keeps nothing when it is refused. A mail password often gives full access: whoever has it can read, send and delete all your mail. The database is not encrypted, so it is kept there as plain text.",
      ),
    ],
    actions: added.map(({ name, address }) => ({
      id: "remove",
      argument: name,
      label: `Remove ${name}`,
      place: "SETTINGS" as const,
      primary: false,
      enabled: true,
      confirm: `Remove the mail account ${name} (${address})? It stops at once. Its password is deleted here and your Approvals for it are taken back.`,
      section: name,
    })),
  };
}

/** Adds the account, or replaces its password, or says which entry is refused. The fake's servers take every password but "wrong". */
function addMailAccount(accounts: FakeFeatureState["mailAccounts"], entered: Map<string, string>): string | undefined {
  const [name = "", address = "", server = "", password = ""] = ["name", "address", "server", "password"].map((key) => entered.get(key));
  if (!/^[a-z0-9]{1,12}$/.test(name)) return "name: Use 1 to 12 lowercase letters or digits, such as work.";
  const known = accounts.added.find((account) => account.name === name);
  if (known && (known.address !== address || known.server !== server))
    return "name: You already have a mail account with this name, at another address or server. Choose another name. To change its password, enter the address and the server it has now.";
  if (!address.includes("@")) return "address: Enter the whole address, such as name@example.org.";
  if (server === "imap.gmail.com") return "server: This is Gmail's server. Connect a Gmail account under the Feature Gmail.";
  if (!server.includes(".")) return "server: Enter the name of the server, such as imap.example.org, without a port.";
  if (password === "" || password === "wrong") return "password: The server refused the address or the password. Many services want an app password here, not the password you sign in with.";
  if (known) known.passwordRefused = undefined;
  else accounts.added.push({ name, address, server, used: false });
  return undefined;
}

/** The value under a config.toml key in the fake's nested, camelCase Harness Settings. */
function leaf(harness: object, key: string): unknown {
  const camel = (part: string) =>
    part.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());
  return key
    .split(".")
    .reduce<unknown>(
      (node, part) =>
        (node as Record<string, unknown> | undefined)?.[camel(part)],
      harness,
    );
}

function setLeaf(harness: object, key: string, value: unknown) {
  const parts = key
    .split(".")
    .map((part) =>
      part.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase()),
    );
  let node = harness as Record<string, unknown>;
  for (const part of parts.slice(0, -1))
    node = (node[part] ??= {}) as Record<string, unknown>;
  node[parts.at(-1)!] = value;
}

interface Setting {
  key: string;
  label: string;
  min?: number;
  max?: number;
  unit?: string;
  note?: string;
}

/** A Feature of the fake whose switch and settings are Harness Settings; `secrets` are never set in the fake. */
interface HarnessBacked {
  id: string;
  name: string;
  summary: string;
  group: FeatureView["group"];
  overview: string;
  surfaces: string[];
  requires: string[];
  reach: FeatureView["reach"];
  crosses: boolean;
  appliesAtRestart: boolean;
  switch: string;
  settings: Setting[];
  secrets: { key: string; label: string; source: string }[];
  fixed: { key: string; label: string; value: string }[];
}

const HARNESS_BACKED: HarnessBacked[] = [
  {
    id: "gmail",
    name: "Gmail",
    summary:
      "Reads your mailbox, read-only: the Mail tab, and a mail the assistant looks up when you ask.",
    group: "CONNECTORS",
    overview:
      "Gmail reads your mailbox, read-only. Every lookup in a conversation asks for an Approval first.\n\nTo set it up: paste the JSON file of your Google \"Desktop app\" client under Settings, press Connect Gmail, turn Gmail on, and restart the backend.",
    surfaces: [
      "The Mail tab",
      "Mail lookups in a conversation, each after an Approval",
    ],
    requires: [],
    reach: [
      {
        kind: "Reads",
        text: "Your mailbox at Google: the inbox list, and a mail you open or the assistant looks up.",
      },
      {
        kind: "Changes",
        text: "Nothing. It cannot send, delete or change a mail.",
      },
    ],
    crosses: true,
    appliesAtRestart: true,
    switch: "connectors.gmail.enabled",
    settings: [],
    secrets: [
      { key: "client_id", label: "Client id", source: "GMAIL_CLIENT_ID" },
      {
        key: "client_secret",
        label: "Client secret",
        source: "GMAIL_CLIENT_SECRET",
      },
      {
        key: "refresh_token",
        label: "Refresh token",
        source: "GMAIL_REFRESH_TOKEN",
      },
    ],
    fixed: [],
  },
  {
    id: "web-search",
    name: "Web search",
    summary:
      "Searches the web through your own SearXNG, after an Approval for every query.",
    group: "CONNECTORS",
    overview:
      "Web search lets the assistant search the web through a SearXNG instance you run. Every query asks for an Approval.",
    surfaces: ["Web searches in a conversation, each after an Approval"],
    requires: [],
    reach: [
      {
        kind: "Sends",
        text: "Each query you approve, to SearXNG, which passes it on to the search engines it uses.",
      },
    ],
    crosses: true,
    appliesAtRestart: true,
    switch: "connectors.web_search.enabled",
    settings: [],
    secrets: [],
    fixed: [
      {
        key: "connectors.web_search.url",
        label: "SearXNG address",
        value: "http://127.0.0.1:8888",
      },
    ],
  },
  {
    id: "calendar",
    name: "Calendar",
    summary:
      "Keeps your Calendars: Personal on this laptop, and a read-only calendar for each secret ICS address.",
    group: "CONNECTORS",
    overview:
      "The assistant keeps its own Calendars. Add a secret ICS address under Settings to read a calendar from elsewhere.",
    surfaces: [
      "The Calendar tab",
      "The Agenda",
      "The calendar tools in a conversation",
      "The next day in Latest developments",
    ],
    requires: [],
    reach: [
      {
        kind: "Reads",
        text: "Your events, from each calendar's secret ICS address.",
      },
      { kind: "Changes", text: "Nothing at the addresses: they are read only." },
    ],
    crosses: true,
    appliesAtRestart: false,
    switch: "calendar.enabled",
    settings: [
      { key: "calendar.create_events", label: "The assistant creates events" },
      { key: "calendar.change_events", label: "The assistant changes events" },
      { key: "calendar.delete_events", label: "The assistant deletes events" },
    ],
    secrets: [],
    fixed: [],
  },
  {
    id: "mail-assist",
    name: "Mail assist",
    summary:
      "Summarises a mail, checks it for phishing and drafts a reply, with the model on this laptop.",
    group: "LOCAL",
    overview:
      "Mail assist summarises a mail, checks it for signs of phishing and drafts a reply, with the model on this laptop.",
    surfaces: ["Summary, check and draft in the Mail tab"],
    requires: ["gmail"],
    reach: [
      {
        kind: "Local only",
        text: "A mail goes to the model on this laptop. Results are kept here, with a cap and a lifetime.",
      },
    ],
    crosses: false,
    appliesAtRestart: false,
    switch: "mail_assist.enabled",
    settings: [
      {
        key: "mail_assist.summarize_on_open",
        label: "Summarise and check on open",
      },
      {
        key: "mail_assist.prefetch",
        label: "Prefetch",
        note: "Summarise and check new mail in the background, before you open it.",
      },
      {
        key: "mail_assist.prefetch_every_hours",
        label: "Prefetch every",
        min: 1,
        max: 168,
        unit: "hours",
      },
      {
        key: "mail_assist.summary.ttl_days",
        label: "Summary lifetime",
        min: 1,
        max: 365,
        unit: "days",
      },
    ],
    secrets: [],
    fixed: [],
  },
  {
    id: "chief-of-staff",
    name: "Chief of staff",
    summary: "Finds what is stuck on a decision of yours and puts it on one list, with options and a recommendation.",
    group: "LOCAL",
    overview: "While you are idle, it reads your Tasks, notes and calendar and lists what waits for a decision of yours.",
    surfaces: ["Decisions in the menu, while it is on"],
    requires: [],
    reach: [
      {
        kind: "Local only",
        text: "Your Tasks, changed Vault notes, their open checkboxes and the next day's calendar go to the model on this laptop, in the background.",
      },
    ],
    crosses: false,
    appliesAtRestart: false,
    switch: "chief_of_staff.enabled",
    settings: [
      { key: "chief_of_staff.interval_minutes", label: "Look every", min: 5, max: 1440, unit: "minutes" },
      { key: "chief_of_staff.max_open", label: "Open decisions at most", min: 1, max: 20 },
      { key: "chief_of_staff.mail", label: "Read the newest inbox mails" },
    ],
    secrets: [],
    fixed: [],
  },
  {
    id: "rounds",
    name: "Scheduled tasks",
    summary:
      "While you are idle, the assistant writes itself a brief of what changed for your next conversation. No task acts.",
    group: "LOCAL",
    overview:
      "While you are idle, Latest developments reads your changed Vault notes, their open checkboxes and the next day's calendar, and writes itself a short brief.",
    surfaces: ["The latest developments, read in your next conversation"],
    requires: [],
    reach: [
      {
        kind: "Local only",
        text: "Your changed Vault notes, their open checkboxes and the next day's calendar go to the model on this laptop, in the background.",
      },
    ],
    crosses: false,
    appliesAtRestart: false,
    switch: "rounds.enabled",
    settings: [
      {
        key: "rounds.quiet_start",
        label: "Quiet from",
        min: 0,
        max: 23,
        unit: "h",
      },
      {
        key: "rounds.quiet_end",
        label: "Quiet until",
        min: 0,
        max: 23,
        unit: "h",
      },
      { key: "rounds.developments", label: "On" },
      { key: "rounds.sources.vault", label: "Read changed notes" },
      { key: "rounds.sources.calendar", label: "Read the calendar" },
      {
        key: "rounds.sources.mail",
        label: "Read the newest inbox mails",
        note: "Asks Gmail for the inbox in the background.",
      },
    ],
    secrets: [],
    fixed: [],
  },
];

function harnessBacked(spec: HarnessBacked, harness: object): FeatureView {
  const ready = spec.secrets.length === 0;
  const on = leaf(harness, spec.switch) === true;
  const fields: FeatureField[] = [
    ...spec.secrets.map((secret) => ({
      key: secret.key,
      label: secret.label,
      kind: "SECRET" as const,
      values: [],
      options: [],
      locked: `Comes from ${secret.source} in the environment of the backend. Set it there and start the backend again.`,
    })),
    ...spec.settings.map((setting) => {
      const value = leaf(harness, setting.key);
      return typeof value === "boolean"
        ? {
            key: setting.key,
            label: setting.label,
            kind: "SWITCH" as const,
            value: String(value),
            values: [],
            options: [],
            note: setting.note,
          }
        : {
            key: setting.key,
            label: setting.label,
            kind: "NUMBER" as const,
            value: String(value ?? ""),
            values: [],
            options: [],
            min: setting.min,
            max: setting.max,
            unit: setting.unit,
            note: setting.note,
          };
    }),
    ...spec.fixed.map((fixed) => ({
      key: fixed.key,
      label: fixed.label,
      kind: "FIXED" as const,
      value: fixed.value,
      values: [],
      options: [],
    })),
  ];
  return {
    id: spec.id,
    name: spec.name,
    summary: spec.summary,
    group: spec.group,
    overview: spec.overview,
    icon: undefined,
    screenshots: [],
    surfaces: spec.surfaces,
    requires: spec.requires,
    waitingFor: [],
    reach: spec.reach,
    crosses: spec.crosses,
    appliesAtRestart: spec.appliesAtRestart,
    stage: ready ? "READY" : "NOT_SET_UP",
    on,
    confirmed: true,
    waitsForRestart: false,
    busy: false,
    status: ready
      ? spec.id === "rounds"
        ? "No Latest developments yet."
        : undefined
      : `Needs ${spec.secrets.map((secret) => secret.label).join(", ")} in the environment of the backend.`,
    fields,
    actions: [
      ...(spec.id === "rounds"
        ? [
            {
              id: "run",
              label: "Run now",
              place: "SETTINGS" as const,
              primary: false,
              enabled: true,
            },
          ]
        : []),
      ...(spec.settings.length > 0
        ? [
            {
              id: "forget",
              label: "Forget setup",
              place: "REMOVE" as const,
              primary: false,
              enabled: true,
              confirm: `Forget the setup of ${spec.name}? It is switched off and its settings go back to the configuration.`,
            },
          ]
        : []),
    ],
  };
}

function vaultFeature(vault: FakeVault, harness: object): FeatureView {
  return {
    id: "vault",
    name: "Vault",
    summary:
      "Your own folder of notes: the assistant searches and reads it, and writes only in its own folder.",
    group: "LOCAL",
    overview:
      "The Vault is your own folder of notes, such as an Obsidian vault.",
    icon: undefined,
    screenshots: [],
    surfaces: [
      "Searching and reading notes in a conversation",
      "The notes you changed last, in each conversation",
    ],
    requires: [],
    waitingFor: [],
    reach: [
      {
        kind: "Reads",
        text: "The notes in the folder you choose, on this laptop.",
      },
      {
        kind: "Writes",
        text: "Only in its own folder inside it. Each write asks for an Approval.",
      },
    ],
    crosses: false,
    appliesAtRestart: false,
    stage: vault.path ? "READY" : "NOT_SET_UP",
    on: leaf(harness, "vault.enabled") === true,
    confirmed: true,
    waitsForRestart: false,
    busy: false,
    status: vault.path ?? undefined,
    fields: [
      {
        key: "path",
        label: "Folder",
        kind: "PATH",
        value: vault.path ?? "",
        values: [],
        options: [],
        note: "The folder of your notes, such as an Obsidian vault.",
      },
      {
        key: "writable_folder",
        label: "The assistant writes in",
        kind: "TEXT",
        value: vault.writableFolder,
        values: [],
        options: [],
      },
    ],
    actions: [
      {
        id: "forget",
        label: "Forget setup",
        place: "REMOVE",
        primary: false,
        enabled: vault.source === "SAVED",
        confirm:
          "Forget the folder you chose for the Vault? Your notes stay where they are.",
      },
    ],
  };
}

export type FeatureAnswer = { status: number; body: unknown };

/**
 * Answers a request under /features, or undefined when the path is not one. `body` is the parsed request body.
 * Changes to Voice notes go to the fake's Harness Settings and Whisper, so /transcription agrees.
 */
export function answerFeatures(
  state: FakeFeatureState,
  speech: FakeSpeech,
  harness: { transcription?: FakeTranscription },
  vault: FakeVault,
  method: string,
  url: string,
  body: unknown,
): FeatureAnswer | undefined {
  const transcription = harness.transcription!;
  const backed = (id: string) => HARNESS_BACKED.find((spec) => spec.id === id);
  const views = () => {
    const all = [
      ...HARNESS_BACKED.filter((spec) => spec.group === "CONNECTORS").map(
        (spec) => harnessBacked(spec, harness),
      ),
      mailAccounts(state.mailAccounts),
      tasks(state),
      voiceNotes(speech, transcription),
      vaultFeature(vault, harness),
      ...HARNESS_BACKED.filter((spec) => spec.group === "LOCAL").map((spec) =>
        harnessBacked(spec, harness),
      ),
    ];
    const on = new Map(all.map((view) => [view.id, view]));
    return all.map((view) => ({
      ...view,
      waitingFor: view.requires
        .filter((id) => !on.get(id)?.on)
        .map((id) => on.get(id)!.name),
    }));
  };
  if (url === "/features" && method === "GET")
    return { status: 200, body: views() };
  const match =
    /^\/features\/([^/]+)(?:\/(switch|settings|secrets|actions)(?:\/([^/]+))?)?$/.exec(
      url,
    );
  if (!match) return undefined;
  const [, id, part, name] = match;
  const view = () => views().find((feature) => feature.id === id)!;
  if (!views().some((feature) => feature.id === id))
    return { status: 404, body: { code: "feature-not-found" } };
  const refuse = (code: string, description?: string) => ({
    status: 409,
    body: { code, description },
  });

  if (!part && method === "GET") return { status: 200, body: view() };
  const spec = backed(id!);
  if (spec || id === "vault") {
    const current = view();
    if (part === "switch" && method === "POST") {
      const { on, confirmed } = body as { on: boolean; confirmed: boolean };
      if (on && current.stage !== "READY")
        return refuse("not-ready", `${current.name} is not set up yet.`);
      if (on && current.waitingFor.length > 0)
        return refuse(
          "requires",
          `Turn on ${current.waitingFor.join(", ")} first.`,
        );
      if (on && current.crosses && !current.on && !confirmed)
        return refuse("confirm-needed");
      setLeaf(harness, spec ? spec.switch : "vault.enabled", on);
      return { status: 200, body: view() };
    }
    if (part === "settings" && method === "PUT") {
      const values = (body as { values: { key: string; value?: string }[] })
        .values;
      if (id === "vault") {
        const path =
          values.find((input) => input.key === "path")?.value?.trim() ??
          vault.path ??
          "";
        if (path === "")
          return {
            status: 400,
            body: {
              code: "invalid-fields",
              description: "path: Choose a folder, or turn the Vault off.",
            },
          };
        vault.path = path;
        vault.writableFolder =
          values
            .find((input) => input.key === "writable_folder")
            ?.value?.trim() || vault.writableFolder;
        vault.source = "SAVED";
        vault.available = true;
        return { status: 200, body: view() };
      }
      for (const input of values) {
        const setting = spec!.settings.find(
          (candidate) => candidate.key === input.key,
        );
        if (!setting)
          return {
            status: 400,
            body: {
              code: "invalid-fields",
              description: `${input.key}: Not a setting of ${spec!.name}.`,
            },
          };
        if (typeof leaf(harness, setting.key) === "boolean")
          setLeaf(harness, setting.key, input.value === "true");
        else {
          const number = Number(input.value);
          if (
            !Number.isInteger(number) ||
            (setting.min !== undefined && number < setting.min) ||
            (setting.max !== undefined && number > setting.max)
          ) {
            return {
              status: 400,
              body: {
                code: "invalid-fields",
                description: `${setting.key}: must be from ${setting.min} to ${setting.max}`,
              },
            };
          }
          setLeaf(harness, setting.key, number);
        }
      }
      return { status: 200, body: view() };
    }
    if (part === "secrets")
      return refuse(
        "secret-from-environment",
        "It comes from the environment of the backend; set it there.",
      );
    if (part === "actions" && method === "POST") {
      if (name === "forget" && id === "vault")
        Object.assign(vault, {
          path: null,
          writableFolder: "Assistant",
          source: "NONE",
          available: false,
        });
      else if (name === "forget") setLeaf(harness, spec!.switch, false);
      else if (name === "run" && id === "rounds") {
        if (!vault.path)
          return refuse(
            "round-no-source",
            "Latest developments did not run: there is nothing to read, no Vault, calendar or mail.",
          );
      } else return { status: 404, body: { code: "unknown-action" } };
      return { status: 200, body: view() };
    }
    return { status: 404, body: { code: "not-found" } };
  }
  if (id === "mail-accounts" && method !== "GET") {
    const accounts = state.mailAccounts;
    if (part === "switch") accounts.on = (body as { on: boolean }).on;
    else if (part === "settings") {
      const { values } = body as { values: { key: string; value?: string }[] };
      const description = addMailAccount(accounts, new Map(values.map(({ key, value }) => [key, value ?? ""])));
      if (description) return { status: 400, body: { code: "invalid-fields", description } };
    } else if (part === "actions" && name === "remove") {
      const { argument } = body as { argument?: string };
      accounts.added = accounts.added.filter((account) => account.name !== argument);
    } else return { status: 404, body: { code: "not-found" } };
    return { status: 200, body: view() };
  }
  if (part === "switch" && method === "POST") {
    const { on, confirmed } = body as { on: boolean; confirmed: boolean };
    if (id === "voice-notes") transcription.enabled = on;
    else {
      if (on && !state.tasks.tokenSet)
        return refuse("not-ready", "Todoist is not set up yet.");
      if (on && !state.tasks.on && !confirmed) return refuse("confirm-needed");
      state.tasks.on = on;
    }
    return { status: 200, body: view() };
  }
  if (part === "settings" && method === "PUT") {
    const values = (
      body as { values: { key: string; value?: string; values: string[] }[] }
    ).values;
    for (const input of values) {
      if (id === "voice-notes" && input.key === "model")
        transcription.model = input.value;
      else if (id === "voice-notes" && input.key === "idle_minutes")
        transcription.idleMinutes = Number(input.value);
      else if (id === "todoist" && input.key === "projects")
        state.tasks.kept = input.values;
      else if (id === "todoist" && input.key === "interval") {
        const minutes = Number(input.value);
        if (!Number.isInteger(minutes) || minutes < 1 || minutes > 1440) {
          return {
            status: 400,
            body: {
              code: "invalid-fields",
              description:
                "interval: A whole number of minutes from 1 to 1440.",
            },
          };
        }
        state.tasks.interval = minutes;
      }
    }
    return { status: 200, body: view() };
  }
  if (part === "secrets" && name === "token" && id === "todoist") {
    if (state.tasks.on)
      return refuse(
        "connected",
        "Turn Todoist off before you replace or remove the token.",
      );
    if (
      method === "PUT" &&
      ((body as { value: string }).value ?? "").trim() === ""
    ) {
      return {
        status: 400,
        body: {
          code: "invalid-fields",
          description: "token: The token is blank.",
        },
      };
    }
    state.tasks.tokenSet = method === "PUT";
    return { status: 200, body: view() };
  }
  if (part === "actions" && method === "POST") {
    const argument = (body as { argument?: string } | undefined)?.argument;
    if (id === "voice-notes" && name === "install") {
      speech.program = "/opt/homebrew/bin/whisper-server";
      const model = transcription.model ?? "large-v3-turbo";
      if (!speech.installed.includes(model)) speech.installed.push(model);
    } else if (id === "voice-notes" && name === "remove-model") {
      speech.installed = speech.installed.filter(
        (installed) => installed !== argument,
      );
    } else if (id === "todoist" && name === "forget") {
      state.tasks = { ...state.tasks, on: false, tokenSet: false };
    } else if (id === "todoist" && name === "remove-data") {
      if (state.tasks.on)
        return refuse(
          "connected",
          "Turn Todoist off first: its next Sync would bring the copy back.",
        );
    } else if (!(id === "todoist" && name === "sync")) {
      return { status: 404, body: { code: "unknown-action" } };
    }
    return { status: 200, body: view() };
  }
  return { status: 404, body: { code: "not-found" } };
}

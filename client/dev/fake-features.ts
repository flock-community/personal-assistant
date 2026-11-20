// The Features page of the fake backend (ADR 0062): Voice notes over the fake's Whisper and Harness Settings, and a task
// Extension whose token, switch and kept projects live in memory. Enough to click through the page with FAKE_BACKEND.

import type { FeatureView } from "../src/capture/port.ts";

export interface FakeSpeech {
  program: string | null;
  installed: string[];
}

export interface FakeTranscription {
  enabled?: boolean;
  model?: string;
  idleMinutes?: number;
}

export interface FakeFeatureState {
  tasks: { tokenSet: boolean; on: boolean; kept: string[]; interval: number };
}

export function createFeatureState(): FakeFeatureState {
  return { tasks: { tokenSet: false, on: false, kept: [], interval: 5 } };
}

const SPEECH_MODELS = [
  { name: "small", label: "Small", bytes: 487_601_967 },
  { name: "large-v3-turbo", label: "Large v3 turbo", bytes: 1_624_555_275 },
];

function size(bytes: number): string {
  return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`;
}

const PROJECTS = [
  { value: "a", label: "Shopping List" },
  { value: "b", label: "Inbox" },
];

function voiceNotes(speech: FakeSpeech, transcription: FakeTranscription): FeatureView {
  const model = SPEECH_MODELS.find((m) => m.name === transcription.model) ?? SPEECH_MODELS[1]!;
  const ready = speech.program !== null && speech.installed.includes(model.name);
  return {
    id: "voice-notes",
    name: "Voice notes",
    summary: "Whisper on this laptop turns speech into text: what you say into the message box, and the voice notes from the phone.",
    group: "VOICE",
    overview: "Whisper runs on this laptop and turns speech into text. The audio never leaves the laptop.",
    icon: undefined,
    screenshots: [],
    surfaces: ["The microphone in the message box", "Voice notes from the phone, transcribed on the laptop"],
    requires: [],
    waitingFor: [],
    reach: [{ kind: "Local only", text: "Speech is turned into text on this laptop. The audio does not leave it." }],
    crosses: false,
    appliesAtRestart: false,
    stage: ready ? "READY" : "NOT_INSTALLED",
    on: transcription.enabled ?? true,
    confirmed: true,
    waitsForRestart: false,
    busy: false,
    status: transcription.enabled ? "Not running, so it uses no memory. It starts when there is speech to transcribe." : "Off. The Whisper server does not run and uses no memory.",
    fields: [
      {
        key: "model",
        label: "Model",
        kind: "CHOICE",
        value: model.name,
        values: [],
        options: SPEECH_MODELS.map((m) => ({ value: m.name, label: m.label, meta: size(m.bytes), note: speech.installed.includes(m.name) ? "On the laptop." : "Not downloaded." })),
      },
      { key: "idle_minutes", label: "Stop Whisper after", kind: "NUMBER", value: String(transcription.idleMinutes ?? 0), values: [], options: [], min: 0, max: 1440, unit: "minutes" },
      { key: "program", label: "whisper-server", kind: "FIXED", value: speech.program ?? "Not installed. Install gets it with Homebrew.", values: [], options: [] },
    ],
    actions: [
      ...(ready ? [] : [{ id: "install", label: `Download ${model.label} (${size(model.bytes)})`, place: "SETTINGS" as const, primary: true, enabled: true }]),
      ...SPEECH_MODELS.filter((m) => speech.installed.includes(m.name)).map((m) => ({
        id: "remove-model",
        argument: m.name,
        label: `Remove ${m.label}`,
        place: "REMOVE" as const,
        primary: false,
        enabled: true,
        confirm: `Remove ${m.label} (${size(m.bytes)}) from the laptop? Download it again to use it.`,
      })),
    ],
  };
}

function tasks(state: FakeFeatureState): FeatureView {
  const { tokenSet, on, kept, interval } = state.tasks;
  const ready = tokenSet || on;
  return {
    id: "todoist",
    name: "Todoist Tasks",
    summary: "Keeps the tasks of the Todoist projects you choose here as Linked Tasks, and carries your changes back to Todoist.",
    group: "CONNECTORS",
    overview: "The tasks of the Todoist projects you choose show up in Tasks as Linked Tasks.",
    icon: undefined,
    screenshots: [],
    surfaces: ["Linked projects and tasks from Todoist in Tasks"],
    requires: [],
    waitingFor: [],
    reach: [
      { kind: "Reads", text: "Your Todoist projects and all their tasks and sub-tasks, on every Sync." },
      { kind: "Changes", text: "A task you complete or reopen here is completed or reopened at Todoist." },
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
      { key: "token", label: "API token", kind: "SECRET", values: [], options: [], secretSource: tokenSet ? "STORED" : undefined, locked: on ? "Turn Todoist off before you replace or remove the token: another token can be another account." : undefined },
      ...(ready
        ? [
            { key: "projects", label: "Projects to keep", kind: "MULTI" as const, values: kept, options: [{ value: "*", label: "All projects, also new ones" }, ...PROJECTS], locked: on ? undefined : "Turn Todoist on to choose what it keeps." },
            { key: "interval", label: "Minutes between two Syncs", kind: "NUMBER" as const, value: String(interval), values: [], options: [], min: 1, max: 1440, unit: "minutes", locked: on ? undefined : "Turn Todoist on to choose what it keeps." },
          ]
        : []),
    ],
    actions: [
      { id: "sync", label: "Sync now", place: "SETTINGS", primary: false, enabled: on },
      { id: "forget", label: "Forget setup", place: "REMOVE", primary: false, enabled: ready, confirm: "Forget the setup of Todoist? It is turned off and its token is removed." },
      { id: "remove-data", label: "Remove its data", place: "REMOVE", primary: false, enabled: !on, note: "Erases the copy kept here. Nothing is deleted at Todoist.", confirm: "Remove what Todoist brought in? Nothing is deleted at Todoist, which keeps everything." },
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
  transcription: FakeTranscription,
  method: string,
  url: string,
  body: unknown,
): FeatureAnswer | undefined {
  const views = () => [voiceNotes(speech, transcription), tasks(state)];
  if (url === "/features" && method === "GET") return { status: 200, body: views() };
  const match = /^\/features\/([^/]+)(?:\/(switch|settings|secrets|actions)(?:\/([^/]+))?)?$/.exec(url);
  if (!match) return undefined;
  const [, id, part, name] = match;
  const view = () => views().find((feature) => feature.id === id)!;
  if (id !== "voice-notes" && id !== "todoist") return { status: 404, body: { code: "feature-not-found" } };
  const refuse = (code: string, description?: string) => ({ status: 409, body: { code, description } });

  if (!part && method === "GET") return { status: 200, body: view() };
  if (part === "switch" && method === "POST") {
    const { on, confirmed } = body as { on: boolean; confirmed: boolean };
    if (id === "voice-notes") transcription.enabled = on;
    else {
      if (on && !state.tasks.tokenSet) return refuse("not-ready", "Todoist is not set up yet.");
      if (on && !state.tasks.on && !confirmed) return refuse("confirm-needed");
      state.tasks.on = on;
    }
    return { status: 200, body: view() };
  }
  if (part === "settings" && method === "PUT") {
    const values = (body as { values: { key: string; value?: string; values: string[] }[] }).values;
    for (const input of values) {
      if (id === "voice-notes" && input.key === "model") transcription.model = input.value;
      else if (id === "voice-notes" && input.key === "idle_minutes") transcription.idleMinutes = Number(input.value);
      else if (id === "todoist" && input.key === "projects") state.tasks.kept = input.values;
      else if (id === "todoist" && input.key === "interval") {
        const minutes = Number(input.value);
        if (!Number.isInteger(minutes) || minutes < 1 || minutes > 1440) {
          return { status: 400, body: { code: "invalid-fields", description: "interval: A whole number of minutes from 1 to 1440." } };
        }
        state.tasks.interval = minutes;
      }
    }
    return { status: 200, body: view() };
  }
  if (part === "secrets" && name === "token" && id === "todoist") {
    if (state.tasks.on) return refuse("connected", "Turn Todoist off before you replace or remove the token.");
    if (method === "PUT" && ((body as { value: string }).value ?? "").trim() === "") {
      return { status: 400, body: { code: "invalid-fields", description: "token: The token is blank." } };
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
      speech.installed = speech.installed.filter((installed) => installed !== argument);
    } else if (id === "todoist" && name === "forget") {
      state.tasks = { ...state.tasks, on: false, tokenSet: false };
    } else if (id === "todoist" && name === "remove-data") {
      if (state.tasks.on) return refuse("connected", "Turn Todoist off first: its next Sync would bring the copy back.");
    } else if (!(id === "todoist" && name === "sync")) {
      return { status: 404, body: { code: "unknown-action" } };
    }
    return { status: 200, body: view() };
  }
  return { status: 404, body: { code: "not-found" } };
}

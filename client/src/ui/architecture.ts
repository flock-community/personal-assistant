/**
 * The live architecture in miniature (docs/live-architecture.md): one icon per component, and the arrows between them
 * lit while the step that crosses them runs. The backend streams the steps from GET /telemetry: names, identifiers,
 * counts and timings, never text.
 */

export type NodeId = "client" | "core" | "context" | "model" | "store" | "consolidation" | "connectors" | "calendar" | "notebook";

export type EdgeId =
  | "ingress"
  | "assemble"
  | "model"
  | "store"
  | "connectors"
  | "calendar"
  | "consolidation-model"
  | "consolidation-store"
  | "notebook-store"
  | "notebook-model";

export interface ArchNode {
  id: NodeId;
  label: string;
  /** What the component does, for the tooltip and the screen reader. */
  role: string;
  x: number;
  y: number;
}

export interface ArchEdge {
  id: EdgeId;
  from: NodeId;
  to: NodeId;
  /** The ingress crosses the network; every other arrow stays on the laptop. */
  guard?: boolean;
}

/** A 3 by 3 grid in a 240 by 216 box: callers above and left, the model and stores right and below. */
export const NODES: readonly ArchNode[] = [
  { id: "calendar", label: "calendar", role: "The calendar, read from its secret ICS address", x: 40, y: 28 },
  { id: "client", label: "client", role: "This app: the Capture Buffer drains to the backend", x: 120, y: 28 },
  { id: "connectors", label: "connectors", role: "Connectors such as Gmail, behind the OutboundPort", x: 200, y: 28 },
  { id: "context", label: "context", role: "Context Assembly builds the prompt", x: 40, y: 108 },
  { id: "core", label: "reply", role: "The reply service: Recall, reply, then Extraction", x: 120, y: 108 },
  { id: "model", label: "model", role: "The local model, through the ModelGateway", x: 200, y: 108 },
  { id: "notebook", label: "notebook", role: "The Notebook the model writes in the vault", x: 40, y: 188 },
  { id: "store", label: "facts", role: "The fact store: Facts, Threads and Sessions in SQLite", x: 120, y: 188 },
  { id: "consolidation", label: "consolidate", role: "Consolidation writes Thread summaries after a close", x: 200, y: 188 },
];

/** Each arrow points the way the call goes; the answer comes back along it. */
export const EDGES: readonly ArchEdge[] = [
  { id: "ingress", from: "client", to: "core", guard: true },
  { id: "assemble", from: "core", to: "context" },
  { id: "model", from: "core", to: "model" },
  { id: "store", from: "core", to: "store" },
  { id: "connectors", from: "core", to: "connectors", guard: true },
  { id: "calendar", from: "core", to: "calendar", guard: true },
  { id: "consolidation-model", from: "consolidation", to: "model" },
  { id: "consolidation-store", from: "consolidation", to: "store" },
  { id: "notebook-store", from: "notebook", to: "store" },
  { id: "notebook-model", from: "notebook", to: "model" },
];

interface Lights {
  edges: EdgeId[];
  nodes: NodeId[];
}

/** Which arrows and icons a step lights. A step not listed here lights nothing. */
export const STEPS: Readonly<Record<string, Lights>> = {
  "batch.receive": { edges: ["ingress"], nodes: ["client", "core"] },
  "session.close": { edges: ["ingress"], nodes: ["client", "core"] },
  turn: { edges: [], nodes: ["core"] },
  recall: { edges: ["store"], nodes: ["core", "store"] },
  "context.assemble": { edges: ["assemble"], nodes: ["core", "context"] },
  "calendar.read": { edges: ["calendar"], nodes: ["core", "calendar"] },
  "model.reply": { edges: ["model"], nodes: ["core", "model"] },
  "model.extract": { edges: ["model"], nodes: ["core", "model"] },
  "model.embed": { edges: ["model"], nodes: ["model"] },
  "connector.call": { edges: ["connectors"], nodes: ["core", "connectors"] },
  "reply.store": { edges: ["store"], nodes: ["core", "store"] },
  "facts.write": { edges: ["store"], nodes: ["core", "store"] },
  "consolidation.read": { edges: ["consolidation-store"], nodes: ["consolidation", "store"] },
  "model.summarize": { edges: ["consolidation-model"], nodes: ["consolidation", "model"] },
  "consolidation.save": { edges: ["consolidation-store"], nodes: ["consolidation", "store"] },
  "notebook.update": { edges: ["notebook-store"], nodes: ["notebook", "store"] },
  "model.page": { edges: ["notebook-model"], nodes: ["notebook", "model"] },
};

/** One frame of GET /telemetry (LiveTelemetry.kt). */
export type StepEvent =
  | { kind: "hello"; at: number }
  | { kind: "start"; id: number; parent?: number; name: string; at: number; keys: Record<string, string> }
  | { kind: "stop"; id: number; parent?: number; name: string; at: number; keys: Record<string, string>; tookMs: number; error?: string };

/** A step that ended stays lit this long, so a step of a few milliseconds is still seen. */
export const LINGER_MS = 700;

export interface LiveState {
  /** The steps under way, by id. A stop whose start came before the stream connected lights nothing. */
  running: ReadonlyMap<number, string>;
  /** Steps that ended, lit until [until]. */
  lingering: readonly { name: string; until: number; failed: boolean }[];
  /** The last step that ended, for the line under the diagram. */
  last?: { name: string; tookMs: number; error?: string };
}

export const IDLE: LiveState = { running: new Map(), lingering: [] };

export function apply(state: LiveState, event: StepEvent, now: number): LiveState {
  if (event.kind === "hello") return IDLE;
  if (event.kind === "start") {
    const running = new Map(state.running);
    running.set(event.id, event.name);
    return { ...state, running };
  }
  const name = state.running.get(event.id);
  const running = new Map(state.running);
  running.delete(event.id);
  return {
    running,
    lingering: name === undefined ? state.lingering : [...state.lingering, { name, until: now + LINGER_MS, failed: event.error !== undefined }],
    last: { name: event.name, tookMs: event.tookMs, error: event.error },
  };
}

/** Drops the steps whose linger ended. Returns the same state when nothing changed, so React skips the render. */
export function prune(state: LiveState, now: number): LiveState {
  const lingering = state.lingering.filter((step) => step.until > now);
  return lingering.length === state.lingering.length ? state : { ...state, lingering };
}

export type Light = "hot" | "failed";

/** What is lit: a running step is hot; one that just ended is hot until its linger ends, or failed when it failed. */
export function lit(state: LiveState): { edges: Map<EdgeId, Light>; nodes: Set<NodeId> } {
  const edges = new Map<EdgeId, Light>();
  const nodes = new Set<NodeId>();
  const light = (name: string, how: Light) => {
    const spec = STEPS[name];
    if (!spec) return;
    spec.edges.forEach((edge) => {
      if (edges.get(edge) !== "hot") edges.set(edge, how);
    });
    spec.nodes.forEach((node) => nodes.add(node));
  };
  state.lingering.forEach((step) => light(step.name, step.failed ? "failed" : "hot"));
  state.running.forEach((name) => light(name, "hot"));
  return { edges, nodes };
}

export function formatMs(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(ms >= 10_000 ? 0 : 1)} s` : `${Math.round(ms)} ms`;
}

/**
 * A recorded shape of one turn and a close, with timings like a 26B model on a desktop GPU, as [start ms, duration
 * ms, step]. Shown when no backend streams its steps, so the diagram explains itself.
 */
export const SAMPLE_TURN: readonly (readonly [number, number, string])[] = [
  [0, 18, "batch.receive"],
  [30, 7400, "turn"],
  [45, 140, "recall"],
  [55, 60, "model.embed"],
  [190, 40, "calendar.read"],
  [235, 9, "context.assemble"],
  [250, 1300, "model.reply"],
  [1560, 600, "connector.call"],
  [2170, 1400, "model.reply"],
  [3580, 7, "reply.store"],
  [3600, 3500, "model.extract"],
  [7110, 110, "model.embed"],
  [7230, 22, "facts.write"],
  [7300, 900, "notebook.update"],
  [7350, 800, "model.page"],
  [8600, 12, "session.close"],
  [8640, 14, "consolidation.read"],
  [8660, 1900, "model.summarize"],
  [10570, 11, "consolidation.save"],
];

const STORAGE_KEY = "architecture-open";

// Whether the miniature is open is a UI setting on this device, like the theme. Storage throws in some private windows.
export function loadArchitectureOpen(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export function saveArchitectureOpen(open: boolean) {
  try {
    localStorage.setItem(STORAGE_KEY, open ? "1" : "0");
  } catch {
    // See loadArchitectureOpen.
  }
}

/** The sample turn as the events the backend would send, timed from [t0]. Ids are negative, so none is the backend's. */
export function sampleEvents(t0: number): { atMs: number; event: StepEvent }[] {
  const events = SAMPLE_TURN.flatMap(([start, took, name], index) => {
    const id = -(index + 1);
    return [
      { atMs: start, event: { kind: "start" as const, id, name, at: t0 + start, keys: {} } },
      { atMs: start + took, event: { kind: "stop" as const, id, name, at: t0 + start + took, keys: {}, tookMs: took } },
    ];
  });
  return events.sort((a, b) => a.atMs - b.atMs);
}

import { useEffect, useReducer, useState, type ReactNode } from "react";
import { EDGES, IDLE, NODES, apply, formatMs, lit, prune, sampleEvents, type ArchNode, type LiveState, type NodeId, type StepEvent } from "./architecture";

const RADIUS = 15;
const SAMPLE_PAUSE_MS = 3500;
const RECONNECT_MS = 3000;

/** One line icon per component, drawn on a 24-unit grid. */
const ICONS: Record<NodeId, ReactNode> = {
  client: (
    <>
      <rect x="7" y="3" width="10" height="18" rx="2" />
      <path d="M11 18h2" />
    </>
  ),
  core: (
    <>
      <rect x="7" y="7" width="10" height="10" rx="1" />
      <path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4" />
    </>
  ),
  context: <path d="M12 3l9 5-9 5-9-5zM3 12l9 5 9-5M3 16l9 5 9-5" />,
  model: <path d="M12 3l2 6 6 2-6 2-2 6-2-6-6-2 6-2z" />,
  store: (
    <>
      <ellipse cx="12" cy="6" rx="7" ry="3" />
      <path d="M5 6v12c0 1.7 3.1 3 7 3s7-1.3 7-3V6M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3" />
    </>
  ),
  consolidation: <path d="M4 5h16l-6 7v6l-4 2v-8z" />,
  connectors: (
    <>
      <rect x="3" y="6" width="18" height="12" rx="2" />
      <path d="M3 8l9 6 9-6" />
    </>
  ),
  calendar: (
    <>
      <rect x="4" y="5" width="16" height="16" rx="2" />
      <path d="M4 10h16M9 3v4M15 3v4" />
    </>
  ),
  notebook: <path d="M6 4h11a2 2 0 012 2v14H8a2 2 0 01-2-2zM6 18a2 2 0 012-2h11" />,
};

type Feed = "connecting" | "live" | "sample";

/**
 * Follows GET /telemetry while [open]. Without a backend that streams its steps, the sample turn plays on a loop, so
 * the diagram still shows what lights when.
 */
function useLiveSteps(open: boolean): { state: LiveState; feed: Feed } {
  const [state, dispatch] = useReducer((current: LiveState, action: StepEvent | "tick") => (action === "tick" ? prune(current, Date.now()) : apply(current, action, Date.now())), IDLE);
  const [feed, setFeed] = useState<Feed>("connecting");

  useEffect(() => {
    if (!open) return;
    let source: EventSource | undefined;
    let live = false;
    let sampleTimers: ReturnType<typeof setTimeout>[] = [];
    let loopTimer: ReturnType<typeof setTimeout> | undefined;
    let retryTimer: ReturnType<typeof setTimeout> | undefined;
    let closed = false;

    const stopSample = () => {
      sampleTimers.forEach(clearTimeout);
      sampleTimers = [];
      clearTimeout(loopTimer);
      loopTimer = undefined;
    };
    const playSample = () => {
      const events = sampleEvents(Date.now());
      sampleTimers = events.map(({ atMs, event }) => setTimeout(() => dispatch(event), atMs));
      loopTimer = setTimeout(playSample, events[events.length - 1]!.atMs + SAMPLE_PAUSE_MS);
    };

    const connect = () => {
      if (closed) return;
      source = new EventSource("/telemetry");
      source.onmessage = (message) => {
        // Placed on this device's clock, which can differ from the backend's. tookMs stays the backend's measure.
        const event = { ...(JSON.parse(message.data) as StepEvent), at: Date.now() };
        if (event.kind === "hello") {
          live = true;
          stopSample();
          setFeed("live");
        }
        dispatch(event);
      };
      source.onerror = () => {
        if (live) {
          live = false;
          dispatch({ kind: "hello", at: Date.now() });
        }
        if (!loopTimer) {
          setFeed("sample");
          playSample();
        }
        // A proxy that answers 502 while the backend restarts ends the stream for good; the browser retries only the rest.
        if (source?.readyState === EventSource.CLOSED) retryTimer = setTimeout(connect, RECONNECT_MS);
      };
    };

    setFeed("connecting");
    connect();
    const ticker = setInterval(() => dispatch("tick"), 100);
    return () => {
      closed = true;
      source?.close();
      stopSample();
      clearTimeout(retryTimer);
      clearInterval(ticker);
      dispatch({ kind: "hello", at: Date.now() });
    };
  }, [open]);

  return { state, feed };
}

const FEED_LABEL: Record<Feed, string> = {
  connecting: "Connecting…",
  live: "Live",
  sample: "Sample turn: the backend streams no steps",
};

const byId = new Map(NODES.map((node) => [node.id, node]));

/** Where an arrow from [from] to [to] starts and ends: on the rims of the two icons, with room for the head. */
function ends(from: ArchNode, to: ArchNode) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = Math.hypot(dx, dy);
  const ux = dx / length;
  const uy = dy / length;
  const start = { x: from.x + ux * (RADIUS + 3), y: from.y + uy * (RADIUS + 3) };
  const tip = { x: to.x - ux * (RADIUS + 3), y: to.y - uy * (RADIUS + 3) };
  const base = { x: tip.x - ux * 6, y: tip.y - uy * 6 };
  const head = `${tip.x},${tip.y} ${base.x - uy * 3.5},${base.y + ux * 3.5} ${base.x + uy * 3.5},${base.y - ux * 3.5}`;
  return { start, base, head };
}

/**
 * The live architecture in miniature (docs/live-architecture.md): an icon per component, and each arrow lit while the
 * step that crosses it runs. It reads step names, identifiers, counts and timings, never text.
 */
export function ArchitectureMini({ id, open }: { id?: string; open: boolean }) {
  const { state, feed } = useLiveSteps(open);
  if (!open) return null;
  const { edges, nodes } = lit(state);

  return (
    // The panel is full screen on a phone, so the miniature sits in it. Beside the transcript the panel has no height to
    // spare, so there it opens next to the panel, over the transcript's margin.
    <section
      id={id}
      aria-label="Live architecture"
      className="flex flex-none flex-col gap-1 rounded-md border border-line bg-page p-2 md:absolute md:top-4 md:left-full md:z-30 md:ml-4 md:w-72 md:shadow-lg"
    >
      <svg viewBox="0 0 240 216" className="w-full" role="img" aria-label="The assistant's components, an arrow lit while a step crosses it">
        {EDGES.map((edge) => {
          const { start, base, head } = ends(byId.get(edge.from)!, byId.get(edge.to)!);
          const light = edges.get(edge.id);
          const tone = light === "failed" ? "text-send" : light ? "text-accent" : "text-line";
          return (
            <g key={edge.id} data-edge={edge.id} data-light={light ?? "off"} className={tone}>
              <line
                x1={start.x}
                y1={start.y}
                x2={base.x}
                y2={base.y}
                stroke="currentColor"
                strokeWidth={light ? 2 : 1.25}
                strokeOpacity={light ? 1 : 0.45}
                strokeDasharray={edge.guard && !light ? "3 3" : undefined}
                className={light === "hot" ? "arch-flow" : undefined}
              />
              <polygon points={head} fill="currentColor" fillOpacity={light ? 1 : 0.45} />
            </g>
          );
        })}
        {NODES.map((node) => {
          const on = nodes.has(node.id);
          return (
            <g key={node.id} data-node={node.id} data-lit={on} transform={`translate(${node.x} ${node.y})`}>
              <title>{node.role}</title>
              <circle r={RADIUS} strokeWidth={on ? 2 : 1.25} className={on ? "fill-crust stroke-accent" : "fill-panel stroke-line"} />
              <g
                transform="translate(-8 -8) scale(0.6667)"
                fill="none"
                stroke="currentColor"
                strokeWidth={1.75}
                strokeLinecap="round"
                strokeLinejoin="round"
                className={on ? "text-accent" : "text-muted"}
              >
                {ICONS[node.id]}
              </g>
              {/* A halo in the ground colour keeps a label legible where an arrow passes under it. */}
              <text
                y={RADIUS + 10}
                textAnchor="middle"
                className={`stroke-page ${on ? "fill-ink" : "fill-muted"}`}
                strokeWidth={3}
                paintOrder="stroke"
                fontSize="9"
              >
                {node.label}
              </text>
            </g>
          );
        })}
      </svg>
      <p className="m-0 flex flex-wrap justify-between gap-x-2 text-xs text-muted">
        <span data-feed={feed} aria-live="polite">
          {FEED_LABEL[feed]}
        </span>
        {state.last && (
          <span className="truncate" data-last-step={state.last.name}>
            {state.last.name} {state.last.error ? `failed (${state.last.error})` : formatMs(state.last.tookMs)}
          </span>
        )}
      </p>
    </section>
  );
}

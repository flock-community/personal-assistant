import { useEffect, useRef, useState } from "react";
import { CaptureBuffer, persistenceState, type PersistenceState } from "../capture/buffer";
import { drain } from "../capture/drain";
import { httpTransport } from "../capture/http-transport";
import { Unreachable, type SessionId } from "../capture/port";
import { Composer } from "./Composer";
import { DevControls } from "./DevControls";
import { Heron, type Posture } from "./Heron";
import { StatusStrip, type BackendStatus } from "./StatusStrip";
import { mergeServerTurns, toLocalTurn, type LocalTurn } from "./turns";

const POLL_INTERVAL_MS = 3000;

export function App() {
  const bufferRef = useRef<CaptureBuffer | null>(null);
  const transportRef = useRef(httpTransport());
  const clientGroupRef = useRef(crypto.randomUUID());
  const sessionIdRef = useRef<SessionId | undefined>(undefined);
  const askedToPersist = useRef(false);
  const pollHandle = useRef<ReturnType<typeof setInterval> | undefined>(undefined);

  const [turns, setTurns] = useState<LocalTurn[]>([]);
  const [pendingCount, setPendingCount] = useState(0);
  const [backend, setBackend] = useState<BackendStatus>({ kind: "unknown" });
  const [persistence, setPersistence] = useState<PersistenceState>("unavailable");

  useEffect(() => {
    let cancelled = false;
    CaptureBuffer.open().then((buffer) => {
      if (cancelled) return;
      bufferRef.current = buffer;
      buffer.pending().then((pending) => setPendingCount(pending.length));
    });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    document.documentElement.style.setProperty("--vvh", "100dvh");
    const viewport = window.visualViewport;
    if (!viewport) return;
    const update = () => document.documentElement.style.setProperty("--vvh", `${viewport.height}px`);
    update();
    viewport.addEventListener("resize", update);
    return () => viewport.removeEventListener("resize", update);
  }, []);

  async function runDrain() {
    const buffer = bufferRef.current;
    if (!buffer) return;
    try {
      const { receipts, unreachable } = await drain(buffer, transportRef.current);
      setBackend(unreachable ? { kind: "unreachable" } : { kind: "reachable", at: formatClock(new Date()) });
      const lastReceipt = receipts.at(-1);
      if (lastReceipt) {
        sessionIdRef.current = lastReceipt.sessionId;
        startPolling();
      }
      const stillPending = new Set((await buffer.pending()).map((c) => c.messageId));
      setPendingCount(stillPending.size);
      setTurns((current) =>
        current.map((turn) =>
          turn.status === "pending" && turn.author === "user" && !stillPending.has(turn.messageId)
            ? { ...turn, status: "stored" }
            : turn,
        ),
      );
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return;
      }
      throw error;
    }
  }

  function startPolling() {
    if (pollHandle.current) return;
    pollHandle.current = setInterval(async () => {
      const sessionId = sessionIdRef.current;
      if (!sessionId || document.visibilityState !== "visible") return;
      try {
        const view = await transportRef.current.getSession(sessionId);
        setBackend({ kind: "reachable", at: formatClock(new Date()) });
        setTurns((current) => mergeServerTurns(current, view.turns));
      } catch (error) {
        if (error instanceof Unreachable) {
          setBackend({ kind: "unreachable" });
          return;
        }
        throw error;
      }
    }, POLL_INTERVAL_MS);
  }

  useEffect(() => {
    return () => {
      if (pollHandle.current) clearInterval(pollHandle.current);
    };
  }, []);

  useEffect(() => {
    function onVisibilityChange() {
      if (document.visibilityState === "hidden") {
        void runDrain();
      } else if (pendingCount > 0) {
        void runDrain();
      }
    }
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => document.removeEventListener("visibilitychange", onVisibilityChange);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingCount]);

  async function onCapture(text: string) {
    const buffer = bufferRef.current;
    if (!buffer) return;

    if (!askedToPersist.current) {
      askedToPersist.current = true;
      const navigatorStorage = navigator.storage;
      persistenceState(
        navigatorStorage && {
          persist: () => navigatorStorage.persist(),
          persisted: () => navigatorStorage.persisted(),
        },
      ).then(setPersistence);
    }

    const capture = await buffer.capture(text, {
      now: () => new Date().toISOString(),
      sessionId: sessionIdRef.current,
      clientGroupRef: sessionIdRef.current ? undefined : clientGroupRef.current,
    });

    setTurns((current) => [
      ...current,
      toLocalTurn({ messageId: capture.messageId, authoredAt: capture.authoredAt, text, author: "user" }, "pending"),
    ]);
    setPendingCount((count) => count + 1);

    void runDrain();
  }

  // Dev-only: produces a long enough session for the stage to overflow and
  // show a scrollbar — a state fix 8's scrollbar theming needs to be
  // capturable in, without typing dozens of real captures by hand.
  function seedLongSession() {
    const now = Date.now();
    const seeded: LocalTurn[] = Array.from({ length: 18 }, (_, i) => {
      const isReply = i % 6 === 5;
      return toLocalTurn(
        {
          messageId: crypto.randomUUID(),
          authoredAt: new Date(now - (18 - i) * 60_000).toISOString(),
          text: isReply
            ? "Stored."
            : `Dev seed turn ${i + 1} — long enough on a long enough session for the stage to scroll.`,
          author: isReply ? "assistant" : "user",
          answers: isReply ? [] : undefined,
        },
        isReply ? "answered" : "stored",
      );
    });
    setTurns((current) => [...current, ...seeded]);
  }

  // Heron size is driven by sessionHasUtterances alone (build-decisions.md
  // §8). Cold open is also a focused composer, so folding composerFocused
  // into this condition made the signature moment render at 56px — the
  // small size was winning the moment it mattered most.
  const isColdOpen = turns.length === 0;
  const posture: Posture = pendingCount > 0 ? "ATTENDING" : "WAITING";

  // r3-fused.png (the brief's compositional reference) shows both at once:
  // the utterance at full size in the thread, labelled pending, *and* an
  // empty timestamped cell in the tray below indexing the queue. The tray
  // cell is never a substitute for the words — hiding the utterance while
  // it is pending is what "the queue holds the only copy for hours"
  // undercuts: a blank cell reads as evidence against the custody claim.
  const pendingTurns = turns.filter((turn) => turn.status === "pending");

  return (
    <div className="app">
      <StatusStrip
        utteranceCount={turns.filter((turn) => turn.author === "user").length}
        backend={backend}
        persistence={persistence}
        showHeron={!isColdOpen}
        posture={posture}
      />
      <div className="stage">
        {isColdOpen ? (
          <div className="cold-open">
            <Heron posture={posture} size="large" />
          </div>
        ) : (
          <div className="turns">
            {turns.map((turn) => (
              <div key={turn.messageId} className={turn.author === "assistant" ? "turn turn--assistant" : "turn"}>
                <div className="turn__label mono">
                  <span>{turn.author === "assistant" ? "ASSISTANT" : "YOU"}</span>
                  {turn.author === "user" && <span>{turn.status.toUpperCase()}</span>}
                </div>
                <p className="turn__text">{turn.text}</p>
              </div>
            ))}
          </div>
        )}
      </div>
      {pendingTurns.length > 0 && (
        <div className="pending-tray" role="status" aria-label={`${pendingTurns.length} pending`}>
          <span className="pending-tray__label mono">IN THE AIR</span>
          <div className="pending-tray__cells">
            {pendingTurns.map((turn) => (
              <div key={turn.messageId} className="pending-cell">
                <svg className="pending-cell__outline" viewBox="0 0 100 56" preserveAspectRatio="none" aria-hidden="true">
                  <polygon
                    points="18,2 98,2 82,54 2,54"
                    fill="none"
                    stroke="#1a1a18"
                    strokeWidth="2"
                    strokeDasharray="4 3"
                    vectorEffect="non-scaling-stroke"
                  />
                </svg>
                <span className="pending-cell__time mono">{formatClock(new Date(turn.authoredAt))}</span>
              </div>
            ))}
          </div>
        </div>
      )}
      <Composer onCapture={onCapture} autoFocus={isColdOpen} />
      {import.meta.env.DEV && <DevControls onSeedLongSession={seedLongSession} />}
    </div>
  );
}

function formatClock(date: Date): string {
  // Dutch and English readers both read 24-hour time unambiguously.
  return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

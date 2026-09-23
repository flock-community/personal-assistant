import { useEffect, useRef, useState } from "react";
import { CaptureBuffer, persistenceState, type PersistenceState } from "../capture/buffer";
import { drain } from "../capture/drain";
import { httpTransport } from "../capture/http-transport";
import { Unreachable, type SessionId } from "../capture/port";
import { BougainvilleaOverhang } from "./BougainvilleaOverhang";
import { Cat } from "./Cat";
import { Composer } from "./Composer";
import { DevControls } from "./DevControls";
import { Header, type BackendStatus } from "./Header";
import { PersistedNotice } from "./PersistedNotice";
import { Plate } from "./Plate";
import { PottedPlant } from "./PottedPlant";
import { derivePosture } from "./posture";
import { mergeServerMessages, toLocalMessage, type LocalMessage } from "./messages";

const POLL_INTERVAL_MS = 3000;

export function App() {
  const bufferRef = useRef<CaptureBuffer | null>(null);
  const transportRef = useRef(httpTransport());
  const clientGroupRef = useRef(crypto.randomUUID());
  const sessionIdRef = useRef<SessionId | undefined>(undefined);
  const askedToPersist = useRef(false);
  const pollHandle = useRef<ReturnType<typeof setInterval> | undefined>(undefined);

  const [messages, setMessages] = useState<LocalMessage[]>([]);
  const [composerHasText, setComposerHasText] = useState(false);
  const [backend, setBackend] = useState<BackendStatus>({ kind: "unknown" });
  const [persistence, setPersistence] = useState<PersistenceState>("unavailable");

  useEffect(() => {
    let cancelled = false;
    CaptureBuffer.open().then((buffer) => {
      if (cancelled) return;
      bufferRef.current = buffer;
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
      setMessages((current) =>
        current.map((message) =>
          message.status === "pending" && message.role === "user" && !stillPending.has(message.messageId)
            ? { ...message, status: "stored" }
            : message,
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
        setMessages((current) => mergeServerMessages(current, view.messages));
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
      } else if (messages.some((message) => message.status === "pending")) {
        void runDrain();
      }
    }
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => document.removeEventListener("visibilitychange", onVisibilityChange);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages]);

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

    // The honesty condition on Send (DESIGN.md, Copy): PENDING appears on
    // the utterance the instant Send is pressed, set here before the drain
    // below ever resolves, and it is never suppressed or delayed.
    setMessages((current) => [
      ...current,
      toLocalMessage({ messageId: capture.messageId, authoredAt: capture.authoredAt, text, role: "user" }, "pending"),
    ]);

    void runDrain();
  }

  // Dev-only: produces a long enough session for the stage to overflow and
  // show a scrollbar — a state fix 8's scrollbar theming needs to be
  // capturable in, without typing dozens of real captures by hand.
  function seedLongSession() {
    const now = Date.now();
    const seeded: LocalMessage[] = Array.from({ length: 18 }, (_, i) => {
      const isReply = i % 6 === 5;
      return toLocalMessage(
        {
          messageId: crypto.randomUUID(),
          authoredAt: new Date(now - (18 - i) * 60_000).toISOString(),
          text: isReply
            ? "Stored."
            : `Dev seed message ${i + 1} — long enough on a long enough session for the stage to scroll.`,
          role: isReply ? "assistant" : "user",
          answers: isReply ? [] : undefined,
        },
        isReply ? "answered" : "stored",
      );
    });
    setMessages((current) => [...current, ...seeded]);
  }

  // Scale and posture are both pure functions of layout booleans
  // (DESIGN.md, "The entity — the cat"): sessionHasUtterances drives scale
  // (large only at the true cold open), and derivePosture folds it together
  // with composerHasText for WAITING/ATTENDING. Neither is driven by what
  // was typed, by reply latency, or by pendingCount — composerHasText is
  // emptiness, not content.
  const sessionHasUtterances = messages.length > 0;
  const isColdOpen = !sessionHasUtterances;
  const posture = derivePosture(sessionHasUtterances, composerHasText);

  return (
    <div className="app relative flex flex-col bg-ground">
      {isColdOpen && <BougainvilleaOverhang />}
      <Header showCat={!isColdOpen} posture={posture} backend={backend} />
      {persistence !== "granted" && <PersistedNotice />}
      <div className="min-h-0 flex-1 overflow-y-auto">
        {isColdOpen ? (
          <div className="relative flex h-full flex-col items-center justify-center gap-6 p-4 text-center">
            <div className="flex items-end gap-4">
              <Cat posture={posture} size="large" />
              {/* Posture also names itself on a plate (DESIGN.md, "The
                  entity — the cat" corollary): the cat's geometry is never
                  the only signal for its state. */}
              <Plate>{posture}</Plate>
            </div>
            <p className="text-lg text-ink">Say the thing.</p>
            {/*
              Potted olive plants flanking the wall, per cyc-coldopen.png.
              Anchored to the panel's own corners rather than placed inline
              beside the cat: the cat's height (and so its width, since it's
              drawn square) tracks the visual viewport and can otherwise grow
              enough to push an inline row past 390px. Anchoring here keeps
              the pots' width fixed and independent of that.
            */}
            <div className="pointer-events-none absolute inset-x-3 bottom-3 flex items-end justify-between">
              <PottedPlant className="h-14 w-auto" />
              <PottedPlant mirrored className="h-12 w-auto" />
            </div>
          </div>
        ) : (
          <div className="mx-auto flex w-full max-w-[70ch] flex-col gap-4 p-4">
            {messages.map((message) => (
              <Message key={message.messageId} message={message} />
            ))}
          </div>
        )}
      </div>
      <div className="h-2 flex-none bg-pavement" aria-hidden="true" />
      <Composer onCapture={onCapture} autoFocus={isColdOpen} onHasTextChange={setComposerHasText} />
      {import.meta.env.DEV && <DevControls onSeedLongSession={seedLongSession} />}
    </div>
  );
}

function Message({ message }: { message: LocalMessage }) {
  if (message.role === "assistant") {
    return (
      <div className="flex justify-start">
        <div className="max-w-[85%] rounded-2xl rounded-bl-sm border border-chrome bg-speech-assistant px-4 py-3 text-ink">
          <span className="sr-only">Assistant: </span>
          <p className="m-0 text-base leading-relaxed" data-message-text>
            {message.text}
          </p>
        </div>
      </div>
    );
  }

  const pending = message.status === "pending";

  return (
    <div className="flex flex-col items-end gap-1">
      <div
        className={
          pending
            ? "max-w-[85%] rounded-2xl rounded-br-sm border-2 border-dashed border-chrome bg-ground px-4 py-3 text-ink"
            : "max-w-[85%] rounded-2xl rounded-br-sm bg-speech-user px-4 py-3 text-white"
        }
      >
        <span className="sr-only">You: </span>
        <p className="m-0 text-base leading-relaxed" data-message-text>
          {message.text}
        </p>
      </div>
      {pending ? (
        <Plate>Pending</Plate>
      ) : (
        <span className="text-xs text-ink/70">Stored · {formatClock(new Date(message.authoredAt))}</span>
      )}
    </div>
  );
}

function formatClock(date: Date): string {
  // Dutch and English readers both read 24-hour time unambiguously.
  return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

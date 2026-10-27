import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { BufferFull, CaptureBuffer, persistenceState, type PersistenceState } from "../capture/buffer";
import { drain } from "../capture/drain";
import { httpTransport } from "../capture/http-transport";
import { followReplies } from "../capture/reply-stream";
import {
  BackendRejected,
  Unreachable,
  type ApprovalChoice,
  type ApprovalId,
  type AuditPage,
  type Disclosure,
  type ModelList,
  type ReplyStats,
  type SessionId,
  type SessionSummary,
  type StandingApproval,
} from "../capture/port";
import { ApprovalCard } from "./ApprovalCard";
import { PrivacyView } from "./PrivacyView";
import { addRequest, disclosuresByReply, dropAfterReply, mergePending, waitingElsewhere, withdrawSession, withError, withOutcome, type ApprovalCardState } from "./approvals";
import { AuditView } from "./AuditView";
import { Composer } from "./Composer";
import { Header, type BackendStatus } from "./Header";
import { Markdown } from "./Markdown";
import { Vine } from "./Mykonos";
import { SessionsPanel } from "./SessionsPanel";
import { derivePosture } from "./posture";
import { sessionLabel, sessionList } from "./sessions";
import { loadTheme, saveTheme, themeFamily, type Theme } from "./theme";
import { ColdOpen, DraftReply, formatClock, Reply, ReplyIndicator, Utterance } from "./Transcript";
import { Meters } from "./Meters";
import { applyReplyUpdate, onReconnect, showsDraft, type Draft } from "./streaming";
import { awaitingReply, mergeServerMessages, replyInProgress, toLocalMessage, type LocalMessage } from "./messages";
import { useReplyChoreography } from "./useReplyChoreography";
import { CELL } from "./CatSprites";
import { LAND_OVERHANG, RING } from "./ReplyStage";

const POLL_INTERVAL_MS = 3000;
// A request waits for the user, not for the backend: the poll then runs every 18 s.
const APPROVAL_POLL_EVERY = 6;
// The title arrives with the first Extraction, after the reply that stops the poll.
const SESSION_LIST_INTERVAL_MS = 15_000;

type CatSource = "reply" | "header";

type DevWindow = Window & { __seedLongSession?: () => void };

/**
 * The medallion the reply choreography's cat jumps out of: the last reply's
 * if at least its centre is inside the transcript's visible area, otherwise
 * the header's.
 */
function departureMedallion(transcript: HTMLElement): { kind: CatSource; element: Element | null } {
  const replies = transcript.querySelectorAll("[data-cat-medallion]");
  const last = replies[replies.length - 1];
  if (last) {
    const box = transcript.getBoundingClientRect();
    const icon = last.getBoundingClientRect();
    const middle = icon.top + icon.height / 2;
    if (middle > box.top && middle < box.bottom) return { kind: "reply", element: last };
  }
  return { kind: "header", element: document.querySelector("header [data-cat-medallion]") };
}

/** Where the cat falls from and lands, decided once per departure. */
interface CatPlacement {
  ring: { left: number; top: number };
  cellLeft: number;
  land: { x: number; y: number };
}

function placeCat(strip: DOMRect, medallion: DOMRect | undefined): CatPlacement {
  // With no medallion to leave, the cat drops in from above the strip.
  const ring = medallion ?? { left: strip.left, top: strip.top - 160 };
  // The landing spot: straight below the ring (the cat drops, it is not
  // thrown), on the strip's floor. The strip carries on from there.
  const ringX = ring.left + RING / 2 - strip.left - CELL.width / 2;
  const cellLeft = Math.min(Math.max(ringX, -LAND_OVERHANG), strip.width - CELL.width);
  const landX = strip.left + cellLeft + CELL.width / 2;
  const landY = strip.bottom - CELL.height / 2;
  return {
    ring: { left: ring.left, top: ring.top },
    cellLeft,
    land: { x: landX - (ring.left + RING / 2), y: landY - (ring.top + RING / 2) },
  };
}

/** Replaceable (ADR 0009): the surface over the capture buffer. */
export function App() {
  const [bufferReady] = useState(() => CaptureBuffer.open());
  const transportRef = useRef(httpTransport());
  // Throwaway: a new session per cold open or close.
  const clientGroupRef = useRef(crypto.randomUUID());
  const sessionIdRef = useRef<SessionId | undefined>(undefined);
  // The same id as state: the reply stream follows it (docs/spec/streaming.md).
  const [streamedSession, setStreamedSession] = useState<SessionId | undefined>(undefined);
  function setSessionId(id: SessionId | undefined) {
    sessionIdRef.current = id;
    setStreamedSession(id);
  }
  const askedToPersist = useRef(false);
  // Counts openSession calls, so a late answer to an earlier open cannot replace a newer Session.
  const openCount = useRef(0);
  const pollTicks = useRef(0);
  const approvalWaiting = useRef(false);
  const pollHandle = useRef<ReturnType<typeof setInterval> | undefined>(undefined);

  const [messages, setMessages] = useState<LocalMessage[]>([]);
  const [composerHasText, setComposerHasText] = useState(false);
  const [backend, setBackend] = useState<BackendStatus>({ kind: "unknown" });
  const [persistence, setPersistence] = useState<PersistenceState>("unavailable");
  const [bufferFull, setBufferFull] = useState(false);
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [sessionsOpen, setSessionsOpen] = useState(false);
  const [thread, setThread] = useState<string | undefined>(undefined);
  const [title, setTitle] = useState<string | undefined>(undefined);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [notebook, setNotebook] = useState<string | undefined>(undefined);
  const [audit, setAudit] = useState<[AuditPage, ...AuditPage[]] | undefined>(undefined);
  const [models, setModels] = useState<ModelList | undefined>(undefined);
  const [viewError, setViewError] = useState<string | undefined>(undefined);
  // The reply the model is still writing, and the meters of the last reply of this Session.
  const [draft, setDraft] = useState<Draft | undefined>(undefined);
  const [stats, setStats] = useState<ReplyStats | undefined>(undefined);
  // Approval prompts of every Session the backend holds one for, and what left the machine (ADR 0020).
  const [approvals, setApprovals] = useState<ApprovalCardState[]>([]);
  const [disclosures, setDisclosures] = useState<Disclosure[]>([]);
  const [privacy, setPrivacy] = useState<{ disclosures: Disclosure[]; standing: StandingApproval[]; error?: string } | undefined>(undefined);
  const transcriptRef = useRef<HTMLElement>(null);
  // The transcript follows new items only while the user is near the bottom.
  const followTranscript = useRef(true);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    saveTheme(theme);
  }, [theme]);

  const family = themeFamily(theme);
  // While a request waits for the user, the assistant is not replying: the turn is held on the answer.
  const awaitingApproval = approvals.some((card) => !card.outcome && card.request.sessionId === streamedSession);
  approvalWaiting.current = awaitingApproval;
  // A stored reply may carry Disclosures, and ends the cards answered before it.
  const storedReplies = messages.filter((message) => message.role === "assistant").length;
  useEffect(() => {
    if (streamedSession) setApprovals((current) => dropAfterReply(current, streamedSession, storedReplies));
    if (storedReplies > 0) void refreshDisclosures();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [storedReplies, streamedSession]);
  // The reply indicator is the cat leaving its medallion for the windmill
  // (choreography.ts). Replies it has not carried home yet are not rendered.
  const { phase, visible } = useReplyChoreography({
    active: replyInProgress(messages, backend) && !awaitingApproval,
    messages,
    enabled: family === "mykonos",
  });

  // Re-pins on the stage's mount and collapse as well as on new items.
  useLayoutEffect(() => {
    const transcript = transcriptRef.current;
    if (transcript && followTranscript.current) transcript.scrollTop = transcript.scrollHeight;
  }, [visible, phase, theme, draft?.text, approvals]);

  // Which medallion the cat leaves: the last reply's, when it is on screen,
  // otherwise the header's (a long reply has scrolled it away, or there is
  // no reply yet). Decided once per departure, after the pin above so it
  // sees the final scroll, and before paint so the fall starts in place.
  // The open Notebook or Audit unmounts the strip: then the decision waits until the
  // strip is back, and a strip remounted mid-trip gets the same placement.
  const [catSource, setCatSource] = useState<CatSource>("reply");
  const placement = useRef<CatPlacement | undefined>(undefined);
  const pageOpen = notebook !== undefined || audit !== undefined || privacy !== undefined;
  useLayoutEffect(() => {
    if (phase === "home") {
      placement.current = undefined;
      return;
    }
    const stage = document.querySelector<HTMLElement>("[data-reply-stage]");
    const drop = document.querySelector<HTMLElement>("[data-cat-drop]");
    const transcript = transcriptRef.current;
    if (!stage || !drop || !transcript) return;
    if (!placement.current) {
      const source = departureMedallion(transcript);
      setCatSource(source.kind);
      placement.current = placeCat(stage.getBoundingClientRect(), source.element?.getBoundingClientRect());
    }
    const { ring, cellLeft, land } = placement.current;
    drop.style.left = `${ring.left}px`;
    drop.style.top = `${ring.top}px`;
    stage.style.setProperty("--x-land", `${cellLeft}px`);
    drop.style.setProperty("--land-x", `${land.x}px`);
    drop.style.setProperty("--land-y", `${land.y}px`);
  }, [phase, pageOpen]);

  function onTranscriptScroll() {
    const transcript = transcriptRef.current;
    if (!transcript) return;
    followTranscript.current = transcript.scrollHeight - transcript.scrollTop - transcript.clientHeight < 80;
  }

  // ADR 0010: the queue drains while the app is open, and queued entries
  // render as pending. Captures left by an earlier visit show and leave now.
  // The user opens a Session first (ADR 0011).
  useEffect(() => {
    let cancelled = false;
    void bufferReady.then(async (buffer) => {
      const leftover = await buffer.pending();
      if (cancelled) return;
      setMessages(leftover.map((capture) => toLocalMessage({ ...capture, role: "user" }, "pending")));
      await openSession(false);
      if (cancelled) return;
      void refreshApprovals();
      void refreshDisclosures();
      void runDrain();
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const viewport = window.visualViewport;
    if (!viewport) return;
    const update = () => {
      const root = document.documentElement.style;
      root.setProperty("--vvh", `${viewport.height}px`);
      root.setProperty("--vvt", `${viewport.offsetTop}px`);
    };
    update();
    viewport.addEventListener("resize", update);
    viewport.addEventListener("scroll", update);
    return () => {
      viewport.removeEventListener("resize", update);
      viewport.removeEventListener("scroll", update);
    };
  }, []);

  // Unreachable is not an error here: captures then open their own Session through the clientGroupRef.
  async function openSession(onboarding: boolean) {
    const ordinal = ++openCount.current;
    try {
      const view = await transportRef.current.openSession(onboarding);
      if (ordinal !== openCount.current) return;
      setBackend({ kind: "reachable", at: formatClock(new Date()) });
      if (!sessionIdRef.current) setSessionId(view.sessionId);
      setMessages((current) => mergeServerMessages(current, view.messages));
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else throw error;
    }
    void refreshSessions();
  }

  // A backend from before the session list rejects the request; the panel then lists only the current Session.
  async function refreshSessions() {
    try {
      setSessions(await transportRef.current.listSessions());
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
    }
  }

  // A backend from before Approvals rejects these requests; the Session then shows none.
  async function refreshApprovals() {
    const fetchedAt = Date.now();
    try {
      const pending = await transportRef.current.listPendingApprovals();
      setApprovals((current) => mergePending(current, pending, fetchedAt, Date.now()));
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
    }
  }

  async function refreshDisclosures() {
    try {
      setDisclosures(await transportRef.current.listDisclosures());
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
    }
  }

  async function onAnswerApproval(id: ApprovalId, choice: ApprovalChoice, reason?: string) {
    try {
      const result = await transportRef.current.answerApproval(id, choice, reason);
      const replies = messages.filter((message) => message.role === "assistant").length;
      setApprovals((current) => withOutcome(current, id, { kind: "decided", ...result }, replies));
      void refreshDisclosures();
      // The reply streams over the socket and is stored; the poll is the durable path to it.
      startPolling();
    } catch (error) {
      const text =
        error instanceof Unreachable
          ? "Backend unreachable. The request is still waiting. Try again."
          : error instanceof BackendRejected
            ? `The backend did not take the answer: ${error.message}`
            : undefined;
      if (text === undefined) throw error;
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      setApprovals((current) => withError(current, id, text));
    }
  }

  function clearSession() {
    stopPolling();
    setPrivacy(undefined);
    setSessionId(undefined);
    setDraft(undefined);
    setStats(undefined);
    clientGroupRef.current = crypto.randomUUID();
    setMessages([]);
    setThread(undefined);
    setTitle(undefined);
    setNotebook(undefined);
    setAudit(undefined);
  }

  // The user's action is the only Onboarding trigger. The new Session replaces the one on screen, which stays open;
  // captures still pending for the old one keep their own sessionId and reach it on the next drain.
  async function startSession(onboarding: boolean) {
    clearSession();
    await openSession(onboarding);
    setSessionsOpen(false);
  }

  /** The user returns to an open Session. Only while nothing is pending: a capture belongs to the Session on screen. */
  async function selectSession(sessionId: SessionId) {
    const ordinal = ++openCount.current;
    let view;
    try {
      view = await transportRef.current.getSession(sessionId);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected) void refreshSessions();
      else throw error;
      return;
    }
    if (ordinal !== openCount.current) return;
    clearSession();
    setBackend({ kind: "reachable", at: formatClock(new Date()) });
    setSessionId(view.sessionId);
    const merged = mergeServerMessages([], view.messages);
    setMessages(merged);
    void refreshApprovals();
    void refreshDisclosures();
    setThread(view.thread);
    setTitle(view.title);
    setSessionsOpen(false);
    followTranscript.current = true;
    if (awaitingReply(merged)) startPolling();
  }

  async function runDrain() {
    const buffer = await bufferReady;
    const { receipts, unreachable } = await drain(buffer, transportRef.current);
    // Reachable only on evidence: a drain with nothing to send proves nothing.
    if (unreachable) setBackend({ kind: "unreachable" });
    else if (receipts.length > 0) setBackend({ kind: "reachable", at: formatClock(new Date()) });
    const lastReceipt = receipts.at(-1);
    if (lastReceipt) {
      if (sessionIdRef.current !== lastReceipt.sessionId) setSessionId(lastReceipt.sessionId);
      startPolling();
      void refreshSessions();
    }
    const stillPending = new Set((await buffer.pending()).map((c) => c.messageId));
    setMessages((current) =>
      current.map((message) =>
        message.status === "pending" && message.role === "user" && !stillPending.has(message.messageId)
          ? { ...message, status: "stored" }
          : message,
      ),
    );
  }

  // The durable path: the stored reply arrives through GetSession, also when the reply stream never opens (ADR 0011).
  // The stream's "done" polls at once, so a streamed reply does not wait for the next tick.
  function startPolling() {
    if (pollHandle.current) return;
    pollTicks.current = 0;
    pollHandle.current = setInterval(() => {
      // While a request waits for the user, nothing new can arrive: poll every APPROVAL_POLL_EVERY ticks.
      if (approvalWaiting.current && ++pollTicks.current % APPROVAL_POLL_EVERY !== 0) return;
      void pollOnce();
    }, POLL_INTERVAL_MS);
  }

  async function pollOnce() {
    const sessionId = sessionIdRef.current;
    if (!sessionId || document.visibilityState !== "visible") return;
    try {
      const view = await transportRef.current.getSession(sessionId);
      if (sessionIdRef.current !== sessionId) return;
      setBackend({ kind: "reachable", at: formatClock(new Date()) });
      setMessages((current) => mergeServerMessages(current, view.messages));
      setThread(view.thread);
      setTitle(view.title);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected) stopPolling();
      else throw error;
    }
  }

  // docs/spec/streaming.md: the reply shows while the model writes it.
  useEffect(() => {
    if (!streamedSession) return;
    return followReplies(
      streamedSession,
      (update) => {
        setDraft((current) => applyReplyUpdate(current, update));
        if (update.kind === "approval_needed" && update.approval) {
          const request = update.approval;
          setApprovals((current) => addRequest(current, request, Date.now()));
          return;
        }
        if (update.kind !== "failed") setStats(update.stats);
        if (update.kind === "done") {
          void pollOnce();
          void refreshDisclosures();
        }
      },
      // A reply stored while the socket was down arrives through the poll.
      () => {
        setDraft(onReconnect);
        void pollOnce();
        void refreshApprovals();
      },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [streamedSession]);

  function stopPolling() {
    clearInterval(pollHandle.current);
    pollHandle.current = undefined;
  }

  useEffect(() => {
    if (!awaitingReply(messages)) stopPolling();
  }, [messages]);

  useEffect(() => stopPolling, []);

  useEffect(() => {
    const handle = setInterval(() => {
      if (document.visibilityState === "visible") void refreshSessions();
    }, SESSION_LIST_INTERVAL_MS);
    return () => clearInterval(handle);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const onVisibilityChange = () => {
      void runDrain();
      if (document.visibilityState === "visible") void refreshApprovals();
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => document.removeEventListener("visibilitychange", onVisibilityChange);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Resolves true once the capture is in the buffer; false leaves the text with the user. */
  async function onCapture(text: string, braindump: boolean): Promise<boolean> {
    if (!askedToPersist.current) {
      askedToPersist.current = true;
      void persistenceState(navigator.storage).then(setPersistence);
    }

    let capture;
    try {
      const buffer = await bufferReady;
      capture = await buffer.capture(text, {
        now: () => new Date().toISOString(),
        braindump: braindump || undefined,
        sessionId: sessionIdRef.current,
        clientGroupRef: sessionIdRef.current ? undefined : clientGroupRef.current,
      });
    } catch (error) {
      if (error instanceof BufferFull) setBufferFull(true);
      return false;
    }
    setBufferFull(false);
    // A new Message from the user withdraws what the Session was waiting on.
    const withdrawnIn = sessionIdRef.current;
    if (withdrawnIn) {
      const replies = messages.filter((message) => message.role === "assistant").length;
      setApprovals((current) => withdrawSession(current, withdrawnIn, replies));
    }

    // Sending brings the transcript back to the bottom, even from far up,
    // so the new utterance and the reply choreography under it are in view.
    // The pin itself is the layout effect on `visible`, which now follows.
    followTranscript.current = true;

    // The honesty condition on Send: PENDING appears on the utterance as
    // soon as it is written, set here before the drain below resolves, and
    // it is never suppressed or delayed.
    setMessages((current) => [
      ...current,
      toLocalMessage({ messageId: capture.messageId, authoredAt: capture.authoredAt, text, role: "user" }, "pending"),
    ]);

    void runDrain();
    return true;
  }

  /** ADR 0011: only the user closes a session. The next capture opens a new one. */
  async function onCloseSession() {
    const sessionId = sessionIdRef.current;
    if (!sessionId) return;
    try {
      await transportRef.current.closeSession(sessionId);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else throw error;
      return;
    }
    clearSession();
    void refreshSessions();
  }

  function onShowSession() {
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setViewError(undefined);
    setSessionsOpen(false);
  }

  async function onToggleNotebook() {
    setViewError(undefined);
    if (notebook !== undefined) {
      setNotebook(undefined);
      return;
    }
    try {
      setNotebook(await transportRef.current.getNotebook());
      setAudit(undefined);
      setPrivacy(undefined);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected) setViewError(`The backend did not return the Notebook: ${error.message}`);
      else throw error;
    }
  }

  async function onToggleAudit() {
    setViewError(undefined);
    if (audit !== undefined) {
      setAudit(undefined);
      return;
    }
    try {
      setAudit(await transportRef.current.getAudit());
      setNotebook(undefined);
      setPrivacy(undefined);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected) setViewError(`The backend did not return the Audit: ${error.message}`);
      else throw error;
    }
  }

  async function onTogglePrivacy() {
    setViewError(undefined);
    if (privacy !== undefined) {
      setPrivacy(undefined);
      return;
    }
    try {
      const [sent, standing] = await Promise.all([transportRef.current.listDisclosures(), transportRef.current.listStandingApprovals()]);
      setPrivacy({ disclosures: sent, standing });
      setNotebook(undefined);
      setAudit(undefined);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected) setViewError(`The backend did not return Privacy Status: ${error.message}`);
      else throw error;
    }
  }

  async function onEraseDisclosure(disclosureId: string) {
    try {
      await transportRef.current.eraseDisclosure(disclosureId);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
      const text = error instanceof Unreachable ? "Backend unreachable. Nothing was erased." : "The backend did not erase it. Reopen Privacy Status to see what is left.";
      setPrivacy((current) => current && { ...current, error: text });
      return;
    }
    const gone = (list: Disclosure[]) => list.filter((disclosure) => disclosure.disclosureId !== disclosureId);
    setDisclosures(gone);
    setPrivacy((current) => current && { ...current, disclosures: gone(current.disclosures), error: undefined });
  }

  async function onRevokeStanding(standingId: string) {
    try {
      await transportRef.current.revokeStandingApproval(standingId);
      setPrivacy((current) => current && { ...current, standing: current.standing.filter((a) => a.standingId !== standingId), error: undefined });
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
      const text = error instanceof Unreachable ? "Backend unreachable. Nothing was revoked." : "The backend did not revoke it. Reopen Privacy Status to see what is still allowed.";
      setPrivacy((current) => current && { ...current, error: text });
    }
  }

  async function listModels() {
    setModels(await transportRef.current.listModels());
  }

  async function switchModel(name: string) {
    setModels(await transportRef.current.switchModel(name));
  }

  // The model switcher shows the current model before it is opened; a backend that does not answer leaves it unknown.
  useEffect(() => {
    listModels().catch(() => undefined);
  }, []);

  // Dev-only, no UI: produces a long enough session for the stage to
  // overflow, so e2e/ can check scrolling without typing dozens of real
  // captures. Exposed as window.__seedLongSession in dev builds only.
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
            : `Dev seed message ${i + 1}, long enough on a long enough session for the stage to scroll.`,
          role: isReply ? "assistant" : "user",
          answers: isReply ? [] : undefined,
        },
        isReply ? "answered" : "stored",
      );
    });
    setMessages((current) => [...current, ...seeded]);
  }
  if (import.meta.env.DEV) (window as DevWindow).__seedLongSession = seedLongSession;

  // Scale and posture are both pure functions of layout booleans:
  // sessionHasUtterances drives scale (large only at the true cold open),
  // and derivePosture folds it together with composerHasText for
  // WAITING/ATTENDING. Neither is driven by what was typed, by reply
  // latency, or by pendingCount; composerHasText is emptiness, not content.
  const sessionHasUtterances = messages.length > 0;
  const isColdOpen = !sessionHasUtterances;
  // The composer sits at mid-height only on the cold open itself, not under the Notebook or Audit.
  const composerCentred = isColdOpen && !pageOpen;
  const posture = derivePosture(sessionHasUtterances, composerHasText);
  const pendingCount = messages.filter((message) => message.role === "user" && message.status === "pending").length;
  const firstMessage = messages[0];
  // The poll stops at the reply, before Extraction names the Session; the session list catches up.
  const listed = sessions.find((session) => session.sessionId === sessionIdRef.current);
  const sessionTitle = firstMessage
    ? sessionLabel({ title: title ?? listed?.title, thread: thread ?? listed?.thread }, firstMessage.authoredAt)
    : "New session";
  const sentByReply = disclosuresByReply(disclosures);
  const askedElsewhere = waitingElsewhere(approvals, streamedSession);
  const byId = new Map(messages.map((message) => [message.messageId, message]));
  // While the cat is out on the strip it is missing from the last reply's
  // medallion, which is where it jumped out. It lands in the new reply's.
  const lastReply = [...visible].reverse().find((message) => message.role === "assistant");
  const catAway = phase !== "home";
  const departedReplyId = catAway && catSource === "reply" ? lastReply?.messageId : undefined;

  /*
   * The dock (notices and composer) moves between mid-height and the bottom
   * edge when the cold open starts or ends. The layout changes at once; the
   * dock then slides from its old place to its new one on transform. Its top
   * is measured on every render, so the start point includes a phone
   * keyboard that opened after the last change.
   */
  const dockRef = useRef<HTMLDivElement>(null);
  const dockLast = useRef<{ top: number; coldOpen: boolean } | undefined>(undefined);
  useLayoutEffect(() => {
    const dock = dockRef.current;
    if (!dock) return;
    const top = dock.getBoundingClientRect().top;
    const last = dockLast.current;
    dockLast.current = { top, coldOpen: composerCentred };
    if (!last || last.coldOpen === composerCentred || last.top === top) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    dock.animate([{ transform: `translateY(${last.top - top}px)` }, { transform: "none" }], {
      duration: 300,
      easing: "ease-out",
    });
  });

  const sessionsPanel = (className: string) => (
    <SessionsPanel
      sessions={sessionList(sessions, sessionIdRef.current)}
      onShowSession={onShowSession}
      onSelectSession={pendingCount === 0 ? (sessionId) => void selectSession(sessionId) : undefined}
      onNewSession={pendingCount === 0 ? () => void startSession(false) : undefined}
      persistence={persistence}
      pendingCount={pendingCount}
      theme={theme}
      onThemeChange={setTheme}
      models={models}
      onListModels={listModels}
      onSwitchModel={switchModel}
      onCloseSession={sessionIdRef.current && pendingCount === 0 ? () => void onCloseSession() : undefined}
      onToggleNotebook={() => void onToggleNotebook()}
      notebookOpen={notebook !== undefined}
      onToggleAudit={() => void onToggleAudit()}
      auditOpen={audit !== undefined}
      onTogglePrivacy={() => void onTogglePrivacy()}
      privacyOpen={privacy !== undefined}
      viewError={viewError}
      onStartOnboarding={() => void startSession(true)}
      className={className}
    />
  );

  return (
    <div className="app flex flex-col bg-page text-ink">
      <Header
        family={family}
        title={sessionTitle}
        posture={posture}
        showCat={!isColdOpen && family === "mykonos"}
        catAway={catAway && catSource === "header"}
        backend={backend}
        pendingCount={pendingCount}
        theme={theme}
        onThemeChange={setTheme}
        sessionsOpen={sessionsOpen}
        onToggleSessions={() => setSessionsOpen((open) => !open)}
      />
      <div className={`relative flex min-h-0 ${composerCentred ? "flex-auto" : "flex-1"}`}>
        {sessionsPanel(`hidden w-64 flex-none md:flex ${family === "terminal" ? "border-r border-line" : ""}`)}
        {family === "mykonos" &&
          (isColdOpen ? (
            /*
              The cold open gets the comp's corner overhang instead of the
              vine. DESIGN.md fences bougainvillea to the Send control and
              "one overhang at the cold open", and a vine running the full
              height would also cross the painted scene and cover the pot
              at its right end.
            */
            <img
              src="/scene/overhang.png"
              alt=""
              aria-hidden="true"
              // A third of this asset is opaque: its cast shadow was
              // generated on a near-white ground, which reads as a pale
              // rectangle over the plaster. Multiplying puts the shadow on
              // the wall and the ground back to nothing, where keying the
              // near-white out would take the shadow with it.
              className="pointer-events-none absolute top-0 right-0 z-10 h-auto w-[40%] max-w-60 mix-blend-multiply"
              width={597}
              height={622}
            />
          ) : (
            <>
              {/* Desktop: the vine grows up the border between the Sessions panel and the transcript. Phone: it hangs from the top right down to the composer. */}
              <Vine className="absolute top-0 left-64 z-10 hidden h-full w-16 -translate-x-1/2 md:block" />
              <Vine hanging className="absolute top-0 right-0 z-10 h-full w-12 md:hidden" />
            </>
          ))}
        {sessionsOpen && sessionsPanel("absolute inset-0 z-20 md:hidden")}
        <main
          ref={transcriptRef}
          onScroll={onTranscriptScroll}
          className="flex min-h-0 flex-1 flex-col overflow-y-auto"
        >
          {privacy !== undefined ? (
            <PrivacyView disclosures={privacy.disclosures} standing={privacy.standing} error={privacy.error} onRevoke={(id) => void onRevokeStanding(id)} onErase={(id) => void onEraseDisclosure(id)} />
          ) : audit !== undefined ? (
            <AuditView pages={audit} />
          ) : notebook !== undefined ? (
            <article aria-label="Notebook" className="mx-auto w-full max-w-[70ch] p-4">
              <div className="leading-relaxed break-words text-ink">
                <Markdown text={notebook} />
              </div>
            </article>
          ) : isColdOpen ? (
            <ColdOpen family={family} posture={posture} backend={backend} persistence={persistence} pendingCount={pendingCount} />
          ) : (
            <div
              className={`mx-auto flex w-full max-w-[70ch] flex-col p-4 ${
                family === "terminal" ? "gap-3" : "gap-5 pr-10 md:pr-4 md:pl-6"
              }`}
            >
              {visible.map((message) =>
                message.role === "assistant" ? (
                  <Reply
                    key={message.messageId}
                    family={family}
                    message={message}
                    posture={posture}
                    answered={(message.answers ?? []).flatMap((id) => byId.get(id) ?? [])}
                    departed={message.messageId === departedReplyId}
                    disclosures={sentByReply.get(message.messageId)}
                  />
                ) : (
                  <Utterance key={message.messageId} family={family} message={message} />
                ),
              )}
              {approvals
                .filter((card) => card.request.sessionId === streamedSession)
                .map((card) => (
                  <ApprovalCard
                    key={card.request.approvalId}
                    family={family}
                    card={card}
                    onAnswer={(choice, reason) => onAnswerApproval(card.request.approvalId, choice, reason)}
                  />
                ))}
              <ReplyIndicator family={family} active={replyInProgress(messages, backend) && !awaitingApproval} phase={phase} />
              {showsDraft(draft, visible) && <DraftReply family={family} posture={posture} draft={draft} />}
            </div>
          )}
        </main>
      </div>
      <div ref={dockRef} className="relative z-10 flex-none">
        <div className={`space-y-1 pb-1 pl-4 text-sm text-muted empty:hidden ${family === "mykonos" ? "pr-32" : "pr-4"}`}>
          {stats && !pageOpen && <Meters stats={stats} />}
          {persistence !== "granted" && (
            <p className="m-0">Storage not persisted. The browser may evict pending captures.</p>
          )}
          {bufferFull && (
            <p role="alert" className="m-0 font-semibold text-ink">
              Buffer full. Nothing new is captured until the backend takes the pending captures.
            </p>
          )}
          {askedElsewhere[0] && (
            <p className="m-0 text-ink">
              {askedElsewhere.length === 1 ? "A request is" : `${askedElsewhere.length} requests are`} waiting for your answer in another Session.{" "}
              <button
                type="button"
                onClick={() => void selectSession(askedElsewhere[0]!.request.sessionId)}
                className="cursor-pointer border-0 bg-transparent p-0 text-accent underline"
              >
                Open that Session
              </button>
            </p>
          )}
          {(backend.kind === "unreachable" || pendingCount > 0) && (
            <p className="m-0">
              {backend.kind === "unreachable" && "Backend unreachable"}
              {backend.kind === "unreachable" && pendingCount > 0 && " · "}
              {pendingCount > 0 && <span className="text-pending">{pendingCount} pending</span>}
            </p>
          )}
        </div>
        {/* Messages belong to a Session: the Notebook and Audit have no composer. Hidden, not unmounted, so a draft survives. */}
        <div hidden={pageOpen}>
          <Composer family={family} onCapture={onCapture} autoFocus={isColdOpen} onHasTextChange={setComposerHasText} />
        </div>
      </div>
      {/*
        At the cold open this spacer holds the composer at mid-height, under
        the cold-open content. When the content and the spacer do not both
        fit (a short window, a phone keyboard), the spacer shrinks first and
        the transcript only after it, so the composer stays on screen. The
        first utterance collapses the spacer and the dock moves to the bottom
        edge. The Composer is not remounted, so the field keeps its focus
        and its text through the move.
      */}
      <div
        aria-hidden="true"
        className={`min-h-0 grow-0 ${composerCentred ? "shrink-1000 basis-[calc(50%-3rem)]" : "basis-0"} ${
          family === "mykonos" ? "bg-crust" : ""
        }`}
      />
    </div>
  );
}

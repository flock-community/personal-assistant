import {
  Fragment,
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { motionToken, prefersReducedMotion, useMediaQuery, usePresence } from "./motion";
import {
  BufferFull,
  CaptureBuffer,
  persistenceKept,
  persistenceState,
  type PersistenceState,
} from "../capture/buffer";
import { drain, settled } from "../capture/drain";
import { httpTransport } from "../capture/http-transport";
import { followReplies } from "../capture/reply-stream";
import {
  BackendRejected,
  ServerFailed,
  FeatureQuestionAsked,
  type FeatureView,
  Unreachable,
  type ApprovalChoice,
  type ApprovalId,
  type AuditPage,
  type CalendarInfo,
  type CalendarListing,
  type Disclosure,
  type ErasableFact,
  type ErasedEverything,
  type FailureReason,
  type HarnessView,
  type MemoryShortfall,
  type MessageId,
  type Mode,
  type ModeCatalog,
  type ModelHealth,
  type ModelList,
  type NotebookReading,
  type PendingAttachment,
  type ReplyStats,
  type SessionId,
  type SessionSummary,
  type SessionView,
  type StandingApproval,
  type SyncView,
  type TranscriptionView,
} from "../capture/port";
import { AttachedMail, ReplyLinks, UseAsDraft } from "./MailChat";
import { ApprovalCard, ApprovalGroupCard } from "./ApprovalCard";
import { PrivacyView } from "./PrivacyView";
import { EraseView, type Outcome } from "./EraseView";
import { EraseEverything } from "./EraseEverything";
import type {
  SyncActions,
  SyncListOutcome,
  SyncOutcome,
} from "./ExtensionSection";
import { RelationsView } from "./RelationsView";
import { relationProblem } from "./relations";
import { TasksView } from "./TasksView";
import { taskProblem, type ExtensionNames } from "./tasks";
import { calendarProblem } from "./calendar";
import type { CalendarActions } from "./CalendarView";
import { CalendarAddresses, type CalendarAddressActions } from "./CalendarAddresses";
import { eraseCommand } from "./erase";
import {
  composerMode,
  heldMode,
  hold,
  loadCachedCatalog,
  loadHeldModes,
  menuModes,
  modeChanges,
  modeCommand,
  release,
  saveCachedCatalog,
  saveHeldModes,
  sessionMode,
  type HoldKeys,
} from "./modes";
import type { ModeActions, ModesOutcome } from "./ModesSection";
import {
  addRequest,
  disclosuresByReply,
  dropAfterReply,
  mergePending,
  waitingElsewhere,
  withdrawSession,
  withError,
  withOutcome,
  groupCards,
  type ApprovalCardState,
} from "./approvals";
import { AuditView } from "./AuditView";
import type { MailAssistActions } from "./MailAssist";
import type { MailAct } from "./MailActs";
import { MailView } from "./MailView";
import type { MailRunActions } from "./MailRun";
import { SettingsView } from "./SettingsView";
import {
  FeaturesView,
  type FeatureActions,
  type FeatureListOutcome,
  type FeatureOutcome,
} from "./FeaturesView";
import { ScheduledView, type ScheduledFeature } from "./ScheduledView";
import { SCHEDULED_TASKS } from "./scheduled";
import { featureMenu, type FeatureViewId } from "./featureMenu";
import { Composer } from "./Composer";
import { BootSequence } from "./BootSequence";
import { Announce } from "./announce";
import { AssistantName } from "./assistantName";
import { backendStatusText, Header, type BackendStatus } from "./Header";
import { NotebookPages } from "./NotebookPages";
import { SessionsPanel } from "./SessionsPanel";
import { derivePosture } from "./posture";
import { deriveReactorState } from "./reactorState";
import type { RelatedPagesActions } from "./RelatedPages";
import { mailHref, parseRoute, ROUTED_VIEWS, viewHref, type PageKind, type RoutedView } from "./route";
import {
  forgetLastSession,
  loadLastSession,
  loadSettleChoices,
  saveLastSession,
  saveSettleChoices,
  sessionLabel,
  sessionList,
  type SessionListItem,
} from "./sessions";
import { Telemetry } from "./Telemetry";
import {
  loadTheme,
  saveTheme,
  tellDesktop,
  THEME_LABELS,
  THEMES,
  type Theme,
} from "./theme";
import { CommandPalette } from "./CommandPalette";
import {
  goLabel,
  jumpTarget,
  keySequence,
  keysLabel,
  menuShortcut,
  SEQUENCE_MS,
  sessionJump,
  SHORTCUT_EVENT,
  ShortcutHints,
  typingIn,
  useDesktop,
  useModifierHints,
  type Command,
  type GoView,
  type MenuCommand,
  type SessionJump,
} from "./shortcuts";
import {
  androidApp,
  androidStore,
  pageLook,
  reactorPlace,
  storedVoiceNoteSession,
  voiceNotesNeedingUser,
} from "./android";
import {
  clientUpdateReady,
  shouldLoadUpdate,
  subscribeClientUpdate,
} from "./update";
import { PhoneSettingsSection } from "./PhoneSettingsSection";
import { ready as laptopReady } from "./transcription";
import { canRecord } from "../capture/recorder";
import { FailedReply } from "./FailedReply";
import { modelProblem } from "./models";
import {
  ColdOpen,
  DraftReply,
  formatClock,
  Reply,
  ReplyIndicator,
  Utterance,
} from "./Transcript";
import { Meters } from "./Meters";
import {
  applyReplyUpdate,
  onReconnect,
  showsDraft,
  type Draft,
} from "./streaming";
import { localInfo } from "./attachments";
import {
  awaitingReply,
  mergeServerMessages,
  replyInProgress,
  toLocalMessage,
  type LocalMessage,
} from "./messages";

// FullCalendar is most of a bundle; only the Calendar tab loads it.
const CalendarView = lazy(() =>
  import("./CalendarView").then((module) => ({ default: module.CalendarView })),
);

const POLL_INTERVAL_MS = 3000;
// A request waits for the user, not for the backend: the poll then runs every 18 s.
const APPROVAL_POLL_EVERY = 6;
// The title arrives with the first Extraction, after the reply that stops the poll.
const SESSION_LIST_INTERVAL_MS = 15_000;
/** How often the open Scheduled tasks view reads its Feature again, as the Features page does when idle. */
const SCHEDULED_READ_MS = 10_000;
// The model server's memory (ADR 0052): the header light follows it.
const MODEL_HEALTH_INTERVAL_MS = 15_000;

/** A reply that failed before it was stored, as the stream said it (ADR 0052). */
interface FailedTurn {
  answers: MessageId[];
  failure?: FailureReason;
  shortfall?: MemoryShortfall;
  /** Why the last retry or switch did not go through. */
  problem?: string;
}

type DevWindow = Window & { __seedLongSession?: () => void };

/** Replaceable (ADR 0009): the surface over the capture buffer. */
/** How often the composer's microphone checks whether the laptop can transcribe (ADR 0061). */
const DICTATION_RECHECK_MS = 30_000;

const SESSIONS_DRAWER = "sessions-drawer";
const TELEMETRY_DRAWER = "telemetry-drawer";
/** localStorage: set once the user opened a view, which ends the phone's first-run hint (ColdOpen). */
const VIEW_SEEN_KEY = "view-seen";
/** How long a closed Session can be brought back before the backend closes it. */
const CLOSE_UNDO_MS = 5000;
/** The heading of each view. */
const VIEW_NAMES = {
  features: "Features",
  settings: "Settings",
  mail: "Mail",
  tasks: "Tasks",
  calendar: "Calendar",
  scheduled: "Scheduled tasks",
  erase: "Erase",
  privacy: "Privacy",
  audit: "Audit",
  notebook: "Notebook",
} as const;

export function App() {
  const [bufferReady] = useState(() => CaptureBuffer.open());
  // The Android app's bridge (ADR 0044): there from the first script, or not at all.
  const [android] = useState(() => androidApp());
  const transportRef = useRef(httpTransport());
  // Throwaway: a new one per cold open or close.
  const clientGroupRef = useRef(crypto.randomUUID());
  const sessionIdRef = useRef<SessionId | undefined>(undefined);
  // The same id as state: the reply stream follows it (docs/spec/streaming.md).
  const [streamedSession, setStreamedSession] = useState<SessionId | undefined>(
    undefined,
  );
  function setSessionId(id: SessionId | undefined) {
    sessionIdRef.current = id;
    setStreamedSession(id);
  }
  const askedToPersist = useRef(false);
  // Counts openSession calls, so a late answer to an earlier open cannot replace a newer Session.
  const openCount = useRef(0);
  const pollTicks = useRef(0);
  const approvalWaiting = useRef(false);
  const pollHandle = useRef<ReturnType<typeof setInterval> | undefined>(
    undefined,
  );

  const [messages, setMessages] = useState<LocalMessage[]>([]);
  const [composerHasText, setComposerHasText] = useState(false);
  // Mode switches the user made before writing, per Session, until the next Message carries them (ADR 0042).
  const [heldModes, setHeldModes] =
    useState<Record<string, Mode>>(loadHeldModes);
  // The Modes the user set up (ADR 0043): the cached catalog until the backend answers.
  const [modeCatalog, setModeCatalog] =
    useState<ModeCatalog>(loadCachedCatalog);
  const [backend, setBackend] = useState<BackendStatus>({ kind: "unknown" });
  const [persistence, setPersistence] = useState<PersistenceState>(
    android ? "app" : "unavailable",
  );
  const [bufferFull, setBufferFull] = useState(false);
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [sessionsOpen, setSessionsOpen] = useState(false);
  const [telemetryOpen, setTelemetryOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const shortcutHints = useModifierHints();
  const desktop = useDesktop();
  const isLg = useMediaQuery("(min-width: 1024px)");
  const isMd = useMediaQuery("(min-width: 768px)");
  const [thread, setThread] = useState<string | undefined>(undefined);
  const [title, setTitle] = useState<string | undefined>(undefined);
  // The mail attached to the Session on screen, when it was opened with Discuss in chat (ADR 0058).
  const [sessionMail, setSessionMail] =
    useState<SessionView["mail"]>(undefined);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [settleChoices, setSettleChoices] = useState(loadSettleChoices);
  const [notebook, setNotebook] = useState<NotebookReading | undefined>(undefined);
  /** The page of the address (#/notebook/<title>) to move to once the Notebook view shows. */
  const [notebookAt, setNotebookAt] = useState<{ page: string; kind?: PageKind } | undefined>(undefined);
  const notebookRef = useRef<HTMLElement>(null);
  const [audit, setAudit] = useState<[AuditPage, ...AuditPage[]] | undefined>(
    undefined,
  );
  const [models, setModels] = useState<ModelList | undefined>(undefined);
  const [assistantName, setAssistantName] = useState("Milo");
  const [calendar, setCalendar] = useState<CalendarListing | undefined>(
    undefined,
  );
  const [calendars, setCalendars] = useState<CalendarInfo[]>([]);
  const [mail, setMail] = useState(false);
  const [tasksOpen, setTasksOpen] = useState(false);
  /** What the Tasks view calls each Connector its items come from: the names of the task Extensions, by id. */
  const [extensionNames, setExtensionNames] = useState<ExtensionNames>({});
  // The mail or task in the address (#/mail/<id>, #/tasks/<id>), from a link in a chat or a reload.
  const [route, setRoute] = useState(() => parseRoute(window.location.hash));
  const routeShown = useRef(false);
  const [calendarOpen, setCalendarOpen] = useState(false);
  const [settings, setSettings] = useState<
    { view?: HarnessView; error?: string } | undefined
  >(undefined);
  /** The Features page (ADR 0069). */
  const [featuresOpen, setFeaturesOpen] = useState(false);
  /** The Feature the Features page shows first when another view sent the user there (Mail: Gmail). */
  const [featureShown, setFeatureShown] = useState<string | undefined>(undefined);
  /** The Scheduled tasks view (ADR 0080), in the menu while its Feature is on. */
  const [scheduledOpen, setScheduledOpen] = useState(false);
  /** Every Feature as last read: the Scheduled tasks view reads its own, and the menu lists the rows of those that are on. */
  const [featureList, setFeatureList] = useState<{ read: true; views: FeatureView[] } | { read: false; error?: string }>({ read: false });
  const scheduledFeature: ScheduledFeature = featureList.read
    ? { read: true, view: featureList.views.find((view) => view.id === SCHEDULED_TASKS) }
    : featureList.error !== undefined
      ? { read: false, error: featureList.error }
      : { read: false };
  const menu = featureList.read ? featureMenu(featureList.views) : [];
  const scheduledOn = menu.some((row) => row.view === "scheduled");
  /** Whether the laptop can transcribe speech recorded in the composer now (ADR 0061). Never inside the Android app. */
  const [dictation, setDictation] = useState(false);
  const noteDictation = useCallback(
    (view: TranscriptionView | undefined) =>
      setDictation(
        !android && canRecord() && view !== undefined && laptopReady(view),
      ),
    [android],
  );
  const [viewError, setViewError] = useState<string | undefined>(undefined);
  /** The settle choices from before the last settle, while its Undo stands (settleSession). */
  const [settling, setSettling] = useState<ReturnType<typeof loadSettleChoices> | undefined>(undefined);
  const settleTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  /** The text of the app's one status region (Announce), such as "Copied". */
  const [announcement, setAnnouncement] = useState("");
  const announce = useCallback((text: string) => {
    // Emptied first, so the same text twice is said twice.
    setAnnouncement("");
    requestAnimationFrame(() => setAnnouncement(text));
  }, []);
  /** The Session the user closed while its Undo stands (onCloseSession). */
  const [closingSession, setClosingSession] = useState<SessionId | undefined>(undefined);
  const closeTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // Leaving the page while the Undo stands closes the Session now; the request may not finish as the page goes.
  useEffect(() => {
    if (!closingSession) return;
    const flush = () => void transportRef.current.closeSession(closingSession).catch(() => undefined);
    window.addEventListener("pagehide", flush);
    return () => window.removeEventListener("pagehide", flush);
  }, [closingSession]);
  // The reply the model is still writing, and the meters of the last reply of this Session.
  const [draft, setDraft] = useState<Draft | undefined>(undefined);
  const [stats, setStats] = useState<ReplyStats | undefined>(undefined);
  const [failed, setFailed] = useState<FailedTurn | undefined>(undefined);
  const [health, setHealth] = useState<ModelHealth | undefined>(undefined);
  // Approval prompts of every Session the backend holds one for, and what left the machine (ADR 0020).
  const [approvals, setApprovals] = useState<ApprovalCardState[]>([]);
  /** Requests the user answered whose answer is still on its way: the Session counts as replying already. */
  const [answering, setAnswering] = useState<ReadonlySet<ApprovalId>>(new Set());
  const [disclosures, setDisclosures] = useState<Disclosure[]>([]);
  const [privacy, setPrivacy] = useState<
    | {
        disclosures: Disclosure[];
        standing: StandingApproval[];
        error?: string;
      }
    | undefined
  >(undefined);
  /** Privacy Status as last rendered, for work that ends long after it started, such as Erase Everything. */
  const privacyRef = useRef(privacy);
  privacyRef.current = privacy;
  // key remounts the view, so each "/erase" line runs its own find step.
  const [erase, setErase] = useState<
    { key: number; request: string } | undefined
  >(undefined);
  const eraseOpenings = useRef(0);
  const eraseRef = useRef(erase);
  eraseRef.current = erase;
  /** True while Erase Everything runs: no capture is sent then. */
  const erasingRef = useRef(false);
  const transcriptRef = useRef<HTMLElement>(null);
  // The transcript follows new items only while the user is near the bottom.
  const followTranscript = useRef(true);
  /** True when items arrived while the user had scrolled up: the New reply chip shows. */
  const [unseen, setUnseen] = useState(false);
  /** The messages on screen when the Session opened: only the ones after it play their entrance. */
  const seenAtOpen = useRef<Set<string> | undefined>(undefined);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    saveTheme(theme);
    tellDesktop(theme);
    // After the theme is on the page: the app draws its Voice notes view in the colours the page now has.
    const look = pageLook(theme);
    android?.call("setLook", look);
    // The browser's own bar takes the page colour too (index.html sets it before first paint).
    if (look.colors.page) document.querySelector('meta[name="theme-color"]')?.setAttribute("content", look.colors.page);
  }, [theme]);

  // While a request waits for the user, the assistant is not replying: the turn is held on the answer.
  const awaitingApproval = approvals.some(
    (card) => !card.outcome && !answering.has(card.request.approvalId) && card.request.sessionId === streamedSession,
  );
  approvalWaiting.current = awaitingApproval;
  // A stored reply may carry Disclosures, and ends the cards answered before it.
  const storedReplies = messages.filter(
    (message) => message.role === "assistant",
  ).length;
  useEffect(() => {
    if (streamedSession)
      setApprovals((current) =>
        dropAfterReply(current, streamedSession, storedReplies),
      );
    if (storedReplies > 0) void refreshDisclosures();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [storedReplies, streamedSession]);
  // A failed reply is shown as failed, not as one still being written; only the Messages it answered are left out.
  const failedIds = new Set(failed?.answers ?? []);
  const failedShown =
    failed !== undefined &&
    messages.some((m) => failedIds.has(m.messageId) && m.status === "stored");
  const replyActive =
    replyInProgress(
      failedShown
        ? messages.filter((m) => !failedIds.has(m.messageId))
        : messages,
      backend,
    ) && !awaitingApproval;
  // The indicator says only that a reply started; when it ends in the same Session, say how. Other failures are FailedReply's alert.
  const replyWas = useRef({ active: false, session: streamedSession });
  useEffect(() => {
    const was = replyWas.current;
    replyWas.current = { active: replyActive, session: streamedSession };
    // Unreachable is not an end: the reply is still owed, and the effect below says the backend went.
    if (!was.active || replyActive || was.session !== streamedSession || backend.kind === "unreachable") return;
    if (awaitingApproval) announce("Approval needed");
    else if (!failedShown) announce("Reply complete");
    else if (failed?.failure === "CANCELLED") announce("Reply stopped");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [replyActive, streamedSession]);
  // The header's ticker shows the backend's state; a screen reader hears when it is lost and when it is back.
  const backendWas = useRef(backend.kind);
  useEffect(() => {
    const was = backendWas.current;
    backendWas.current = backend.kind;
    if (backend.kind === "unreachable" && was !== "unreachable") announce(`Backend ${backendStatusText(backend).toLowerCase()}`);
    else if (backend.kind === "reachable" && was === "unreachable") announce("Backend connected");
  }, [backend, announce]);
  // The names are read each time the Tasks view opens. Without them an item shows its Connector's id.
  useEffect(() => {
    if (!tasksOpen) return;
    let current = true;
    transportRef.current.listSyncs().then(
      (views) =>
        current &&
        setExtensionNames(
          Object.fromEntries(views.map((view) => [view.id, view.name])),
        ),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [tasksOpen]);
  const pageOpen =
    notebook !== undefined ||
    audit !== undefined ||
    privacy !== undefined ||
    erase !== undefined ||
    mail ||
    tasksOpen ||
    calendarOpen ||
    scheduledOpen ||
    settings !== undefined ||
    featuresOpen;
  // The open view, in the order the page picks it: its name heads the page, and a routed one is in the address.
  const viewKey = featuresOpen
    ? "features"
    : settings !== undefined
      ? "settings"
      : mail
        ? "mail"
        : tasksOpen
          ? "tasks"
          : calendarOpen
            ? "calendar"
            : scheduledOpen
              ? "scheduled"
              : erase !== undefined
              ? "erase"
              : privacy !== undefined
                ? "privacy"
                : audit !== undefined
                  ? "audit"
                  : notebook !== undefined
                    ? "notebook"
                    : undefined;

  // Re-pins on new items, on the indicator's mount, and as the draft grows.
  useLayoutEffect(() => {
    const transcript = transcriptRef.current;
    // #main also scrolls the views: an open view keeps its place, and a late load does not drop it to its bottom.
    if (transcript && followTranscript.current && !pageOpen)
      transcript.scrollTop = transcript.scrollHeight;
  }, [messages, replyActive, theme, draft?.text, approvals, pageOpen]);

  function onTranscriptScroll() {
    const transcript = transcriptRef.current;
    if (!transcript) return;
    followTranscript.current =
      transcript.scrollHeight - transcript.scrollTop - transcript.clientHeight <
      80;
    if (followTranscript.current) setUnseen(false);
  }

  const itemCount = messages.length + approvals.length + (draft ? 1 : 0);
  const lastItemCount = useRef(itemCount);
  useEffect(() => {
    if (itemCount > lastItemCount.current && !followTranscript.current) setUnseen(true);
    lastItemCount.current = itemCount;
  }, [itemCount]);

  /** The New reply chip: to the latest item, and the focus to the composer. */
  function showLatest() {
    const transcript = transcriptRef.current;
    transcript?.scrollTo({ top: transcript.scrollHeight, behavior: prefersReducedMotion() ? "auto" : "smooth" });
    followTranscript.current = true;
    setUnseen(false);
    dockRef.current?.querySelector("textarea")?.focus();
  }

  // Captures left by an earlier visit need the real state before the first new one asks persist() (ADR 0010).
  useEffect(() => {
    void navigator.storage
      ?.persisted?.()
      .then((persisted) => persisted && setPersistence("granted"));
  }, []);

  // ADR 0010: the queue drains while the app is open, and queued entries
  // render as pending. Captures left by an earlier visit show and leave now.
  // The user opens a Session first (ADR 0011).
  // Started once the Session of a cold open is on screen: what arrives before it would land in that Session.
  const [started, setStarted] = useState(false);
  useEffect(() => {
    let cancelled = false;
    void bufferReady.then(async (buffer) => {
      const leftover = await buffer.pending();
      if (cancelled) return;
      setMessages(
        leftover.map((capture) =>
          toLocalMessage(
            {
              ...capture,
              role: "user",
              attachments: capture.attachments?.map((a) => localInfo(a)),
            },
            "pending",
          ),
        ),
      );
      if (!(await resumeSession())) await openSession(false);
      if (cancelled) return;
      setStarted(true);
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

  useEffect(() => {
    if (streamedSession) saveLastSession(streamedSession);
  }, [streamedSession]);

  /** A cold open returns to the Session last on screen while it is still open (PER-139). */
  async function resumeSession(): Promise<boolean> {
    const last = loadLastSession();
    if (!last) return false;
    const ordinal = ++openCount.current;
    let view;
    try {
      view = await transportRef.current.getSession(last);
    } catch (error) {
      if (error instanceof Unreachable || error instanceof BackendRejected)
        return false;
      throw error;
    }
    if (ordinal !== openCount.current || view.closedAt !== undefined)
      return false;
    setBackend({ kind: "reachable", at: formatClock(new Date()) });
    setSessionId(view.sessionId);
    setThread(view.thread);
    setTitle(view.title);
    setSessionMail(view.mail);
    setMessages((current) => mergeServerMessages(current, view.messages));
    if (awaitingReply(mergeServerMessages([], view.messages))) startPolling();
    void refreshSessions();
    return true;
  }

  // Unreachable is not an error here: captures then open their own Session through the clientGroupRef.
  async function openSession(onboarding: boolean) {
    const ordinal = ++openCount.current;
    try {
      const view = await transportRef.current.openSession(onboarding);
      if (ordinal !== openCount.current) return;
      setBackend({ kind: "reachable", at: formatClock(new Date()) });
      if (!sessionIdRef.current) setSessionId(view.sessionId);
      seenAtOpen.current = undefined;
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
      setApprovals((current) =>
        mergePending(current, pending, fetchedAt, Date.now()),
      );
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

  async function onAnswerApproval(
    id: ApprovalId,
    choice: ApprovalChoice,
    reason?: string,
  ) {
    setAnswering((current) => new Set(current).add(id));
    try {
      const result = await transportRef.current.answerApproval(
        id,
        choice,
        reason,
      );
      const replies = messages.filter(
        (message) => message.role === "assistant",
      ).length;
      setApprovals((current) =>
        withOutcome(current, id, { kind: "decided", ...result }, replies),
      );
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
    } finally {
      setAnswering((current) => {
        const next = new Set(current);
        next.delete(id);
        return next;
      });
    }
  }

  function closeViews() {
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setErase(undefined);
    setMail(false);
    setTasksOpen(false);
    setCalendarOpen(false);
    setSettings(undefined);
    setFeaturesOpen(false);
    setScheduledOpen(false);
  }

  useEffect(() => {
    const onHashChange = () => setRoute(parseRoute(window.location.hash));
    window.addEventListener("hashchange", onHashChange);
    return () => window.removeEventListener("hashchange", onHashChange);
  }, []);

  useEffect(() => {
    const wasShown = routeShown.current;
    routeShown.current = false;
    if (route === undefined) {
      // The browser's Back from a routed tab returns to the chat.
      if (wasShown) closeViews();
      return;
    }
    setViewError(undefined);
    closeViews();
    setSessionsOpen(false);
    if ("mail" in route || "search" in route) setMail(true);
    else if ("task" in route) setTasksOpen(true);
    else if ("view" in route) openRoutedView(route.view);
    else void showNotebook(route);
  }, [route]);

  /** A view of an address such as #/calendar. The toggles open it, as nothing is open after closeViews. */
  function openRoutedView(view: RoutedView) {
    if (view === "mail") setMail(true);
    else if (view === "notebook") void showNotebook();
    else if (view === "erase") openErase("");
    else if (view === "tasks") setTasksOpen(true);
    else if (view === "calendar") setCalendarOpen(true);
    else if (view === "scheduled") setScheduledOpen(true);
    else if (view === "features") setFeaturesOpen(true);
    else if (view === "settings") void onToggleSettings();
    else if (view === "audit") void onToggleAudit();
    else void onTogglePrivacy();
  }

  // Leaving the tab a route opened drops the address, or a reload would return to that tab.
  useEffect(() => {
    const shown =
      route !== undefined &&
      ("task" in route ? tasksOpen : "page" in route ? notebook !== undefined : "view" in route ? viewKey === route.view : mail);
    if (routeShown.current && !shown) {
      window.history.replaceState(null, "", window.location.pathname + window.location.search);
      setRoute(undefined);
    }
    routeShown.current = shown;
  }, [route, mail, tasksOpen, notebook, viewKey]);

  // A view with an address of its own name puts it in the hash, as the Mail tab does a mail, without a history step;
  // leaving it takes it out. The address of a mail, a task or a page stays: the effect above owns it.
  useEffect(() => {
    const current = parseRoute(window.location.hash);
    if (current && !("view" in current)) return;
    const routed = ROUTED_VIEWS.find((view) => view === viewKey);
    const wanted = routed ? viewHref(routed) : "";
    if ((current ? window.location.hash : "") !== wanted)
      window.history.replaceState(null, "", wanted || window.location.pathname + window.location.search);
  }, [viewKey]);

  // The phone's first-run hint under the starters stays until the user opens a view the first time.
  const [viewSeen, setViewSeen] = useState(() => {
    try {
      return localStorage.getItem(VIEW_SEEN_KEY) === "true";
    } catch {
      return false;
    }
  });
  useEffect(() => {
    if (!viewKey || viewSeen) return;
    setViewSeen(true);
    try {
      localStorage.setItem(VIEW_SEEN_KEY, "true");
    } catch {
      // Storage throws in some private windows; the hint then shows again next time.
    }
  }, [viewKey, viewSeen]);

  // A view that opens (a row, a G sequence, the palette, an address) enters with a short rise, and takes the focus
  // unless something in it took it already, so the keys and a screen reader go on from the view and not the row.
  const shownView = useRef(viewKey);
  useEffect(() => {
    if (shownView.current === viewKey) return;
    shownView.current = viewKey;
    const main = transcriptRef.current;
    const root = main?.firstElementChild;
    if (!viewKey || !main || !(root instanceof HTMLElement)) return;
    if (!prefersReducedMotion()) {
      // The motion tokens (app.css) set its pace, so the rise matches every other arrival.
      root.animate?.([{ opacity: 0, transform: "translateY(4px)" }, {}], {
        duration: motionToken("--dur-base"),
        easing: motionToken("--ease-out"),
      });
    }
    const focus = document.activeElement;
    if (focus && focus !== main && main.contains(focus)) return;
    if (!root.hasAttribute("tabindex")) root.tabIndex = -1;
    root.focus({ preventScroll: true });
  }, [viewKey]);

  // A page of the address: the heading that reads as the page's title takes the focus (the model writes the heading).
  // With none, the view itself does, so the user stays in the view.
  useEffect(() => {
    if (notebook === undefined || notebookAt === undefined) return;
    setNotebookAt(undefined);
    const wanted = notebookAt.page.toLowerCase();
    // The kind is one of PAGE_KINDS (parseRoute), so it is safe in the selector.
    const selector = notebookAt.kind ? `section[data-kind="${notebookAt.kind}"] h2` : "h2";
    const headings = [...(notebookRef.current?.querySelectorAll<HTMLElement>(selector) ?? [])];
    const heading =
      headings.find((h) => h.textContent?.trim().toLowerCase() === wanted) ??
      notebookRef.current;
    if (!heading) return;
    heading.tabIndex = -1;
    heading.focus();
    heading.scrollIntoView({ block: "start" });
  }, [notebook, notebookAt]);

  /** The Mail tab opened or closed a mail: the address follows, without a step in the browser's history. */
  const onMailOpenId = useCallback((id: string | undefined) => {
    if (id === undefined) {
      // Closing the mail is not the browser's Back: the Mail tab stays, at its own address.
      const current = parseRoute(window.location.hash);
      if (current && ("mail" in current || "search" in current)) window.history.replaceState(null, "", viewHref("mail"));
      routeShown.current = false;
      setRoute(undefined);
      return;
    }
    window.history.replaceState(null, "", mailHref(id));
    setRoute({ mail: id });
  }, []);

  function clearSession() {
    stopPolling();
    closeViews();
    seenAtOpen.current = undefined;
    setUnseen(false);
    setSessionId(undefined);
    setDraft(undefined);
    setStats(undefined);
    setFailed(undefined);
    clientGroupRef.current = crypto.randomUUID();
    setMessages([]);
    setThread(undefined);
    setTitle(undefined);
    setSessionMail(undefined);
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
    showSession(view);
  }

  /** The Session replaces the one on screen. */
  function showSession(view: SessionView) {
    clearSession();
    setBackend({ kind: "reachable", at: formatClock(new Date()) });
    setSessionId(view.sessionId);
    const merged = mergeServerMessages([], view.messages);
    setMessages(merged);
    void refreshApprovals();
    void refreshDisclosures();
    setThread(view.thread);
    setTitle(view.title);
    setSessionMail(view.mail);
    setSessionsOpen(false);
    followTranscript.current = true;
    if (awaitingReply(merged)) startPolling();
  }

  /**
   * Discuss in chat (ADR 0058): the Session the backend opened on the mail replaces the one on screen, as a new
   * Session does; captures still pending for the old one keep their own sessionId.
   */
  async function discussMail(mailId: string) {
    const view = await mailCall(() => transportRef.current.discussMail(mailId));
    ++openCount.current;
    showSession(view);
  }
  const discussRef = useRef(discussMail);
  discussRef.current = discussMail;

  async function removeSessionMail() {
    const sessionId = sessionIdRef.current;
    if (!sessionId) return;
    const view = await mailCall(() =>
      transportRef.current.removeSessionMail(sessionId),
    );
    if (sessionIdRef.current === sessionId) setSessionMail(view.mail);
  }

  async function hasMailDraft(mailId: string): Promise<boolean> {
    return (
      (await mailCall(() => transportRef.current.getMailAssist(mailId)))
        .draft !== undefined
    );
  }

  async function saveReplyAsDraft(mailId: string, text: string) {
    await mailCall(() => transportRef.current.saveMailDraft(mailId, text));
  }

  async function runDrain() {
    // What is captured while Erase Everything runs stays here, and is dropped with the rest once it is done.
    if (erasingRef.current) return;
    const buffer = await bufferReady;
    const { receipts, unreachable } = await drain(buffer, transportRef.current);
    // Reachable only on evidence: a drain with nothing to send proves nothing.
    if (unreachable) setBackend({ kind: "unreachable" });
    else if (receipts.length > 0)
      setBackend({ kind: "reachable", at: formatClock(new Date()) });
    const lastReceipt = receipts.at(-1);
    if (lastReceipt) {
      if (sessionIdRef.current !== lastReceipt.sessionId)
        setSessionId(lastReceipt.sessionId);
      startPolling();
      void refreshSessions();
    }
    const stillPending = new Set(
      (await buffer.pending()).map((c) => c.messageId),
    );
    setMessages((current) =>
      current.map((message) =>
        message.status === "pending" &&
        message.role === "user" &&
        !stillPending.has(message.messageId)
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
      if (
        approvalWaiting.current &&
        ++pollTicks.current % APPROVAL_POLL_EVERY !== 0
      )
        return;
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
      setSessionMail(view.mail);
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
        if (update.kind === "failed") {
          // Stop on this device already left out every Message it found unanswered, the queued ones too.
          setFailed((current) => ({
            answers:
              update.failure === "CANCELLED" && current?.failure === "CANCELLED"
                ? [...new Set([...current.answers, ...update.answers])]
                : update.answers,
            failure: update.failure,
            shortfall: update.shortfall,
          }));
          void refreshHealth();
          return;
        }
        setStats(update.stats);
        // A reply to the failed Messages is under way again, from this device or another.
        setFailed((current) =>
          current && update.answers.some((id) => current.answers.includes(id))
            ? undefined
            : current,
        );
        if (update.kind === "done") {
          // The reply may have renamed the assistant.
          void refreshAssistantName();
          void refreshHealth();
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
    refreshCalendar().catch(() => undefined);
    void featureActions.onList();
    const handle = setInterval(() => {
      if (document.visibilityState !== "visible") return;
      void refreshSessions();
      refreshCalendar().catch(() => undefined);
      void featureActions.onList();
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
    return () =>
      document.removeEventListener("visibilitychange", onVisibilityChange);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Resolves true once the capture is in the buffer; false leaves the text with the user. */
  /** Where the composer's Mode switch is held for the Session on screen. */
  function currentHoldKeys(): HoldKeys {
    return {
      sessionId: sessionIdRef.current,
      clientGroupRef: clientGroupRef.current,
    };
  }

  function updateHeldModes(
    update: (held: Record<string, Mode>) => Record<string, Mode>,
  ) {
    setHeldModes((current) => {
      const next = update(current);
      if (next !== current) saveHeldModes(next);
      return next;
    });
  }

  /** The user switched the Mode for the Session on screen. A switch back to the Session's own Mode holds nothing. */
  function onModeChange(mode: Mode) {
    const keys = currentHoldKeys();
    updateHeldModes((held) =>
      hold(held, keys, mode, sessionMode(messages, modeCatalog)),
    );
  }

  /** Resolves true once the capture is in the buffer; false leaves the text with the user. */
  async function onCapture(
    text: string,
    mode: Mode,
    attachments: PendingAttachment[] = [],
  ): Promise<boolean> {
    const eraseRequest =
      attachments.length === 0 ? eraseCommand(text) : undefined;
    if (eraseRequest !== undefined) {
      openErase(eraseRequest);
      return true;
    }
    const switchTo =
      attachments.length === 0 ? modeCommand(text, modeCatalog) : undefined;
    if (switchTo !== undefined) {
      onModeChange(switchTo);
      return true;
    }
    if (!askedToPersist.current && !android) {
      askedToPersist.current = true;
      void persistenceState(navigator.storage).then(setPersistence);
    }

    let capture;
    try {
      const buffer = await bufferReady;
      capture = await buffer.capture(text, {
        now: () => new Date().toISOString(),
        mode,
        sessionId: sessionIdRef.current,
        clientGroupRef: sessionIdRef.current
          ? undefined
          : clientGroupRef.current,
        attachments,
      });
    } catch (error) {
      if (error instanceof BufferFull) setBufferFull(true);
      return false;
    }
    setBufferFull(false);
    // The Message carries the Mode now; the Session takes it from there.
    const sentFrom = currentHoldKeys();
    updateHeldModes((held) => release(held, sentFrom));
    // A new Message from the user withdraws what the Session was waiting on.
    const withdrawnIn = sessionIdRef.current;
    if (withdrawnIn) {
      const replies = messages.filter(
        (message) => message.role === "assistant",
      ).length;
      setApprovals((current) => withdrawSession(current, withdrawnIn, replies));
    }

    // Sending brings the transcript back to the bottom, even from far up,
    // so the new utterance and the reply indicator under it are in view.
    // The pin itself is the layout effect on `messages`, which now follows.
    followTranscript.current = true;

    // The honesty condition on Send: PENDING appears on the utterance as
    // soon as it is written, set here before the drain below resolves, and
    // it is never suppressed or delayed.
    setMessages((current) => [
      ...current,
      toLocalMessage(
        {
          messageId: capture.messageId,
          authoredAt: capture.authoredAt,
          text,
          role: "user",
          mode,
          ...(attachments.length
            ? { attachments: attachments.map((a) => localInfo(a)) }
            : {}),
        },
        "pending",
      ),
    ]);

    void runDrain();
    return true;
  }

  /**
   * ADR 0011: only the user closes a session. The next capture opens a new one. The Session leaves the screen and the
   * list at once; the backend closes it CLOSE_UNDO_MS later, until when Undo brings it back.
   */
  function onCloseSession() {
    const sessionId = sessionIdRef.current;
    if (!sessionId) return;
    // One Undo at a time: an earlier close goes through now.
    if (closingSession) void finishClose(closingSession);
    clearSession();
    setClosingSession(sessionId);
    announce("Session closed.");
    closeTimer.current = setTimeout(() => void finishClose(sessionId), CLOSE_UNDO_MS);
  }

  async function finishClose(sessionId: SessionId) {
    clearTimeout(closeTimer.current);
    closeTimer.current = undefined;
    try {
      await transportRef.current.closeSession(sessionId);
    } catch (error) {
      // The Session stays open, and its row comes back.
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else throw error;
    } finally {
      setClosingSession((current) => (current === sessionId ? undefined : current));
    }
    void refreshSessions();
  }

  function undoClose() {
    clearTimeout(closeTimer.current);
    closeTimer.current = undefined;
    const sessionId = closingSession;
    setClosingSession(undefined);
    if (sessionId && pendingCount === 0) void selectSession(sessionId);
  }

  function onShowSession() {
    closeViews();
    setViewError(undefined);
    setSessionsOpen(false);
  }

  /** The Notebook view, at the page of the address when there is one (a link in the Mail tab). */
  async function showNotebook(at?: { page: string; kind?: PageKind }) {
    try {
      setNotebook(await transportRef.current.getNotebook());
      if (at) setNotebookAt(at);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected)
        setViewError(`The backend did not return the Notebook: ${error.message}`);
      else throw error;
    }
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
      setErase(undefined);
      setMail(false);
      setTasksOpen(false);
      setCalendarOpen(false);
      setSettings(undefined);
      setFeaturesOpen(false);
      setScheduledOpen(false);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected)
        setViewError(
          `The backend did not return the Notebook: ${error.message}`,
        );
      else throw error;
    }
  }

  function onToggleMail() {
    setViewError(undefined);
    if (mail) {
      setMail(false);
      setTasksOpen(false);
      setCalendarOpen(false);
      return;
    }
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setErase(undefined);
    setSettings(undefined);
    setFeaturesOpen(false);
    setScheduledOpen(false);
    setCalendarOpen(false);
    setSessionsOpen(false);
    setTasksOpen(false);
    setMail(true);
  }

  function onToggleTasks() {
    setViewError(undefined);
    if (tasksOpen) {
      setTasksOpen(false);
      return;
    }
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setErase(undefined);
    setSettings(undefined);
    setFeaturesOpen(false);
    setScheduledOpen(false);
    setMail(false);
    setCalendarOpen(false);
    setSessionsOpen(false);
    setTasksOpen(true);
  }

  function onToggleFeatures() {
    setViewError(undefined);
    setFeatureShown(undefined);
    if (featuresOpen) {
      setFeaturesOpen(false);
      setScheduledOpen(false);
      return;
    }
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setErase(undefined);
    setMail(false);
    setTasksOpen(false);
    setCalendarOpen(false);
    setSettings(undefined);
    setSessionsOpen(false);
    setTelemetryOpen(false);
    setScheduledOpen(false);
    setFeaturesOpen(true);
  }

  function onToggleScheduled() {
    setViewError(undefined);
    if (scheduledOpen) {
      setScheduledOpen(false);
      return;
    }
    closeViews();
    setSessionsOpen(false);
    setTelemetryOpen(false);
    setScheduledOpen(true);
  }

  /** The Feature on the Features page, as Mail sends the user to Gmail. */
  function openFeature(id: string) {
    onToggleFeatures();
    setFeatureShown(id);
  }

  async function onToggleSettings() {
    setViewError(undefined);
    if (settings !== undefined) {
      setSettings(undefined);
      setFeaturesOpen(false);
      setScheduledOpen(false);
      return;
    }
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setErase(undefined);
    setMail(false);
    setTasksOpen(false);
    setCalendarOpen(false);
    setSessionsOpen(false);
    setTelemetryOpen(false);
    setFeaturesOpen(false);
    setScheduledOpen(false);
    setSettings({});
    try {
      const view = await transportRef.current.getHarness();
      setSettings((current) => current && { view });
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        setSettings(
          (current) =>
            current && {
              error: "Backend unreachable. The settings could not be read.",
            },
        );
      } else if (error instanceof BackendRejected) {
        setSettings(
          (current) =>
            current && {
              error: `The backend did not return the settings: ${error.message}`,
            },
        );
      } else throw error;
    }
  }

  /** A write of the settings page, its failure in words. Unreachable marks the backend so for the whole client. */
  async function harnessCall(
    work: () => Promise<HarnessView>,
  ): Promise<Outcome<HarnessView>> {
    try {
      return { ok: true, value: await work() };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem: "Backend unreachable. Nothing was saved.",
        };
      }
      if (error instanceof BackendRejected)
        return { ok: false, problem: error.message };
      throw error;
    }
  }

  const syncCall = useCallback(
    async (work: () => Promise<SyncView>): Promise<SyncOutcome> => {
      try {
        return { ok: true, value: await work() };
      } catch (error) {
        if (error instanceof Unreachable) {
          setBackend({ kind: "unreachable" });
          return {
            ok: false,
            problem: "Backend unreachable. Nothing was saved.",
          };
        }
        if (error instanceof BackendRejected)
          return { ok: false, problem: error.message, code: error.code };
        throw error;
      }
    },
    [],
  );
  /** A call of the Features page (ADR 0069), its failure in words; a question the user must answer comes back as one. */
  const featureCall = useCallback(
    async (work: () => Promise<FeatureView>): Promise<FeatureOutcome> => {
      try {
        const value = await work();
        setFeatureList((current) =>
          current.read ? { read: true, views: current.views.map((view) => (view.id === value.id ? value : view)) } : current,
        );
        // A Feature can change what the composer offers, such as its microphone.
        void transportRef.current
          .getTranscription()
          .then(noteDictation, () => undefined);
        return { ok: true, value };
      } catch (error) {
        if (error instanceof Unreachable) {
          setBackend({ kind: "unreachable" });
          return {
            ok: false,
            problem: "Backend unreachable. Nothing was changed.",
          };
        }
        if (error instanceof FeatureQuestionAsked)
          return {
            ok: false,
            problem: error.message,
            code: error.code,
            question: error.question,
          };
        if (error instanceof BackendRejected)
          return { ok: false, problem: error.message, code: error.code };
        throw error;
      }
    },
    [noteDictation],
  );
  const readFeatures = useCallback(async (): Promise<FeatureListOutcome> => {
    try {
      return { ok: true, value: await transportRef.current.listFeatures() };
    } catch (error) {
      if (error instanceof ServerFailed)
        return {
          ok: false,
          problem: "Couldn't read the Features. The backend ran into an error.",
        };
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem: "Couldn't read the Features. The backend is unreachable.",
        };
      }
      if (error instanceof BackendRejected)
        return {
          ok: false,
          problem: `The backend did not return the Features: ${error.message}`,
        };
      throw error;
    }
  }, []);
  /** Every read of the Features also says which are on, so the menu lists their rows, or not. */
  function noteFeatures(outcome: FeatureListOutcome): FeatureListOutcome {
    setFeatureList((current) =>
      outcome.ok
        ? { read: true, views: outcome.value }
        : current.read
          ? current
          : { read: false, error: outcome.problem },
    );
    return outcome;
  }
  const featureActions = useMemo<FeatureActions>(
    () => ({
      onList: async () => noteFeatures(await readFeatures()),
      onSwitch: (id, on, confirmed) =>
        featureCall(() =>
          transportRef.current.switchFeature(id, on, confirmed),
        ),
      onSave: (id, values) =>
        featureCall(() => transportRef.current.saveFeatureSettings(id, values)),
      onSetSecret: (id, key, value) =>
        featureCall(() =>
          transportRef.current.setFeatureSecret(id, key, value),
        ),
      onRemoveSecret: (id, key) =>
        featureCall(() => transportRef.current.removeFeatureSecret(id, key)),
      onAction: async (id, action, argument) => {
        const outcome = await featureCall(() =>
          transportRef.current.runFeatureAction(id, action, argument),
        );
        // An action can open a Session, as a Scheduled Task run now does.
        void refreshSessions();
        return outcome;
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [featureCall, readFeatures],
  );
  // Open, it reads the Feature again as the Features page does, so a run's result shows without a reload.
  useEffect(() => {
    if (!scheduledOpen) return;
    void featureActions.onList();
    const handle = setInterval(() => {
      if (document.visibilityState === "visible") void featureActions.onList();
    }, SCHEDULED_READ_MS);
    return () => clearInterval(handle);
  }, [scheduledOpen, featureActions]);
  const listSyncs = useCallback(async (): Promise<SyncListOutcome> => {
    try {
      return { ok: true, value: await transportRef.current.listSyncs() };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem: "Backend unreachable. Nothing was saved.",
        };
      }
      if (error instanceof BackendRejected)
        return { ok: false, problem: error.message };
      throw error;
    }
  }, []);
  /**
   * The task Extensions the Settings page still shows: only those that are not a Feature, such as one the build no
   * longer ships but that stored rows still name (ADR 0046). The others are on the Features page.
   */
  const listOrphanSyncs = useCallback(async (): Promise<SyncListOutcome> => {
    const all = await listSyncs();
    if (!all.ok) return all;
    const features = await transportRef.current
      .listFeatures()
      .catch(() => [] as FeatureView[]);
    return {
      ok: true,
      value: all.value.filter(
        (view) => !features.some((feature) => feature.id === view.id),
      ),
    };
  }, [listSyncs]);
  const modeCall = useCallback(
    async (work: () => Promise<ModeCatalog>): Promise<ModesOutcome> => {
      try {
        return { ok: true, value: await work() };
      } catch (error) {
        if (error instanceof Unreachable) {
          setBackend({ kind: "unreachable" });
          return {
            ok: false,
            problem: "Backend unreachable. Nothing was saved.",
          };
        }
        if (error instanceof BackendRejected)
          return { ok: false, problem: error.message, code: error.code };
        throw error;
      }
    },
    [],
  );
  const modeActions = useMemo<ModeActions>(
    () => ({
      onLoad: () => modeCall(() => transportRef.current.getModes()),
      onSave: (catalog) =>
        modeCall(() => transportRef.current.saveModes(catalog)),
      onSaved: (catalog) => {
        setModeCatalog(catalog);
        saveCachedCatalog(catalog);
      },
    }),
    [modeCall],
  );

  /** The laptop's Transcription for the phone's settings; undefined when it cannot be read. */
  const laptopTranscription = useCallback(async (): Promise<
    TranscriptionView | undefined
  > => {
    try {
      return await transportRef.current.getTranscription();
    } catch {
      return undefined;
    }
  }, []);
  // The composer's microphone follows the laptop: read at start, when the settings page opens or closes, when the
  // window comes back to the front, and every half minute. An install that finished after the start, a backend that
  // was not up yet, or Whisper set up from another device then shows the microphone without a reload.
  useEffect(() => {
    if (android || !canRecord()) return;
    let current = true;
    const read = () =>
      void laptopTranscription().then((view) => current && noteDictation(view));
    const visible = () => document.visibilityState === "visible" && read();
    read();
    const timer = setInterval(visible, DICTATION_RECHECK_MS);
    window.addEventListener("focus", read);
    document.addEventListener("visibilitychange", visible);
    return () => {
      current = false;
      clearInterval(timer);
      window.removeEventListener("focus", read);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [
    android,
    laptopTranscription,
    noteDictation,
    settings === undefined,
    featuresOpen,
  ]);
  const transcribeSpeech = useCallback(
    (wav: Blob) => transportRef.current.transcribe(wav),
    [],
  );

  const syncActions = useMemo<SyncActions>(
    () => ({
      onList: listOrphanSyncs,
      onConnect: (extension) =>
        syncCall(() => transportRef.current.connectSync(extension)),
      onDisconnect: (extension) =>
        syncCall(() => transportRef.current.disconnectSync(extension)),
      onSave: (extension, settings) =>
        syncCall(() => transportRef.current.saveSync(extension, settings)),
      onRunNow: (extension) =>
        syncCall(() => transportRef.current.runSync(extension)),
      onSetToken: (extension, token) =>
        syncCall(() => transportRef.current.setSyncToken(extension, token)),
      onRemoveToken: (extension) =>
        syncCall(() => transportRef.current.removeSyncToken(extension)),
    }),
    [syncCall, listOrphanSyncs],
  );

  function onToggleCalendar() {
    setViewError(undefined);
    if (calendarOpen) {
      setCalendarOpen(false);
      return;
    }
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setErase(undefined);
    setMail(false);
    setTasksOpen(false);
    setSettings(undefined);
    setFeaturesOpen(false);
    setScheduledOpen(false);
    setSessionsOpen(false);
    setCalendarOpen(true);
  }

  /** A read of the Mail or Calendar tab. Unreachable marks the backend so for the whole client; the view words the failure. */
  const mailCall = useCallback(
    async <T,>(work: () => Promise<T>): Promise<T> => {
      try {
        return await work();
      } catch (error) {
        if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
        throw error;
      }
    },
    [],
  );
  const onMailLabels = useCallback(
    () => mailCall(() => transportRef.current.listMailLabels()),
    [mailCall],
  );
  const onMailList = useCallback(
    (query: string, after?: string) =>
      mailCall(() => transportRef.current.listMail(query, after)),
    [mailCall],
  );
  const onMailDrafts = useCallback(
    (after?: string) =>
      mailCall(() => transportRef.current.listMailDrafts(after)),
    [mailCall],
  );
  const onMailAct = useCallback(
    (id: string, act: MailAct, choice?: ApprovalChoice) =>
      mailCall(() => {
        const transport = transportRef.current;
        if (act === "archive") return transport.archiveMail(id, choice);
        if (act === "unarchive") return transport.unarchiveMail(id, choice);
        return act === "spam" ? transport.reportSpamMail(id, choice) : transport.unreportSpamMail(id, choice);
      }),
    [mailCall],
  );
  const onMailGet = useCallback(
    (id: string) => mailCall(() => transportRef.current.getMail(id)),
    [mailCall],
  );
  const mailAssist = useMemo<MailAssistActions>(
    () => ({
      onSettings: () =>
        mailCall(() => transportRef.current.getHarness()).then(
          (view) => view.settings,
        ),
      onAssist: (id) => mailCall(() => transportRef.current.getMailAssist(id)),
      onSummarize: (id) =>
        mailCall(() => transportRef.current.summarizeMail(id)),
      onCheck: (id) => mailCall(() => transportRef.current.checkMail(id)),
      onRevise: (id, current, instruction) =>
        mailCall(() =>
          transportRef.current.reviseMailDraft(id, current, instruction),
        ),
      onSave: (id, body) =>
        mailCall(() => transportRef.current.saveMailDraft(id, body)),
      onDiscard: (id) =>
        mailCall(() => transportRef.current.deleteMailDraft(id)),
      onDiscuss: (id) => discussRef.current(id),
      onPropose: (id) =>
        mailCall(() => transportRef.current.proposeMailAct(id)),
      onCreateTask: (title) =>
        mailCall(() =>
          transportRef.current.createTask(undefined, title, ""),
        ).then((task) => task.taskId),
      onDeleteTask: (taskId) =>
        mailCall(() => transportRef.current.deleteTask(taskId)),
    }),
    [mailCall],
  );
  const mailRun = useMemo<MailRunActions>(
    () => ({
      onReport: () => mailCall(() => transportRef.current.getMailRun()),
      onRun: () => mailCall(() => transportRef.current.runMailInbox()),
      onClose: (id, closed) =>
        mailCall(() => transportRef.current.closeMailRunRow(id, closed)),
      onApply: (id, tasks) => mailCall(() => transportRef.current.applyMailRunRow(id, tasks)),
      onUndo: (id) => mailCall(() => transportRef.current.undoMailRunRow(id)),
      onInform: (id, note, text, choice) =>
        mailCall(() => transportRef.current.informMailRunRow(id, note, text, choice)),
      onInformUndo: (id, choice) =>
        mailCall(() => transportRef.current.undoInformMailRunRow(id, choice)),
    }),
    [mailCall],
  );
  const mailRelated = useMemo<RelatedPagesActions>(
    () => ({
      onRelated: (id) => mailCall(() => transportRef.current.relatedPages(id)),
      onPeople: () => mailCall(() => transportRef.current.listRelations()),
      onLink: (relationId, address) =>
        mailCall(() => transportRef.current.addRelationAddress(relationId, address)),
    }),
    [mailCall],
  );
  const onCalendarRange = useCallback(
    (from: string, to: string) =>
      mailCall(() => transportRef.current.getCalendar(from, to)),
    [mailCall],
  );
  const calendarCallRef = useRef(calendarCall);
  calendarCallRef.current = calendarCall;
  const calendarActions = useMemo<CalendarActions>(() => {
    const call = <T,>(work: () => Promise<T>) => calendarCallRef.current(work);
    return {
      onRange: onCalendarRange,
      onCreateCalendar: (draft) => call(() => transportRef.current.createCalendar(draft)),
      onEditCalendar: (id, draft) => call(() => transportRef.current.editCalendar(id, draft)),
      onDeleteCalendar: (id) => call(() => transportRef.current.deleteCalendar(id)),
      onCreateEvent: (draft) => call(() => transportRef.current.createEvent(draft)),
      onEditEvent: (id, draft) => call(() => transportRef.current.editEvent(id, draft)),
      onDeleteEvent: (id) => call(() => transportRef.current.deleteEvent(id)),
    };
  }, [onCalendarRange]);
  const calendarAddressActions = useMemo<CalendarAddressActions>(() => {
    const call = <T,>(work: () => Promise<T>) => calendarCallRef.current(work);
    return {
      onList: () => call(() => transportRef.current.listIcsCalendars()),
      onAdd: (name, address) => call(() => transportRef.current.addIcsCalendar(name, address)),
      onRemove: (id) => call(() => transportRef.current.removeIcsCalendar(id)),
    };
  }, []);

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
      setErase(undefined);
      setMail(false);
      setTasksOpen(false);
      setCalendarOpen(false);
      setSettings(undefined);
      setFeaturesOpen(false);
      setScheduledOpen(false);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected)
        setViewError(`The backend did not return the Audit: ${error.message}`);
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
      const [sent, standing] = await Promise.all([
        transportRef.current.listDisclosures(),
        transportRef.current.listStandingApprovals(),
      ]);
      setPrivacy({ disclosures: sent, standing });
      setNotebook(undefined);
      setAudit(undefined);
      setErase(undefined);
      setMail(false);
      setTasksOpen(false);
      setCalendarOpen(false);
      setSettings(undefined);
      setFeaturesOpen(false);
      setScheduledOpen(false);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (error instanceof BackendRejected)
        setViewError(
          `The backend did not return Privacy: ${error.message}`,
        );
      else throw error;
    }
  }

  async function onEraseDisclosure(disclosureId: string) {
    try {
      await transportRef.current.eraseDisclosure(disclosureId);
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
      const text =
        error instanceof Unreachable
          ? "Backend unreachable. Nothing was erased."
          : "The backend did not erase it. Reopen Privacy to see what is left.";
      setPrivacy((current) => current && { ...current, error: text });
      return;
    }
    const gone = (list: Disclosure[]) =>
      list.filter((disclosure) => disclosure.disclosureId !== disclosureId);
    setDisclosures(gone);
    setPrivacy(
      (current) =>
        current && {
          ...current,
          disclosures: gone(current.disclosures),
          error: undefined,
        },
    );
  }

  /** Opens Erase with the user's words, from the Records panel or a "/erase" line in the composer (ADR 0013). */
  function openErase(request: string) {
    setNotebook(undefined);
    setAudit(undefined);
    setPrivacy(undefined);
    setMail(false);
    setTasksOpen(false);
    setCalendarOpen(false);
    setSettings(undefined);
    setFeaturesOpen(false);
    setScheduledOpen(false);
    setViewError(undefined);
    setSessionsOpen(false);
    eraseOpenings.current += 1;
    setErase({ key: eraseOpenings.current, request });
  }

  function onToggleErase() {
    if (erase !== undefined) setErase(undefined);
    else openErase("");
  }

  async function findFacts(request: string): Promise<Outcome<ErasableFact[]>> {
    try {
      return { ok: true, value: await transportRef.current.findFacts(request) };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem: "Backend unreachable. Nothing was searched.",
        };
      }
      if (error instanceof BackendRejected)
        return {
          ok: false,
          problem: `The backend did not search: ${error.message}`,
        };
      throw error;
    }
  }

  async function eraseFacts(factIds: string[]): Promise<Outcome<string[]>> {
    try {
      const erased = await transportRef.current.eraseFacts(factIds);
      // The Session on screen may show an erased Fact among those its replies recalled.
      void pollOnce();
      return { ok: true, value: erased };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem: "Backend unreachable. Find again to see what is left.",
        };
      }
      if (error instanceof BackendRejected)
        return {
          ok: false,
          problem: `The backend did not erase: ${error.message}`,
        };
      throw error;
    }
  }

  /** A call of the People view, its failure in words. Unreachable marks the backend so for the whole client. */
  async function relationCall<T>(
    work: () => Promise<T>,
    refreshSession = false,
  ): Promise<Outcome<T>> {
    try {
      const value = await work();
      // An erased Fact may be among those the replies of the Session on screen recalled.
      if (refreshSession) void pollOnce();
      return { ok: true, value };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem:
            "Backend unreachable. Nothing was changed that the list does not show.",
        };
      }
      if (error instanceof BackendRejected)
        return {
          ok: false,
          problem: relationProblem(error.code, error.message),
        };
      throw error;
    }
  }

  /** A call of the Tasks view, its failure in words. Unreachable marks the backend so for the whole client. */
  async function taskCall<T>(work: () => Promise<T>): Promise<Outcome<T>> {
    try {
      return { ok: true, value: await work() };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return {
          ok: false,
          problem:
            "Backend unreachable. Nothing was changed that the list does not show.",
        };
      }
      if (error instanceof BackendRejected) {
        return {
          ok: false,
          problem: taskProblem(error.code, error.message, extensionNames),
        };
      }
      throw error;
    }
  }

  /**
   * Erase Everything (ADR 0041). Once the backend erased it, nothing of it stays on this device either: the captures
   * not yet sent, the Session last on screen, and what the client shows. A new Session opens as at a cold start.
   */
  async function eraseEverything(
    confirmation: string,
    vaultNotes: boolean,
  ): Promise<Outcome<ErasedEverything>> {
    erasingRef.current = true;
    let erasedAll = false;
    try {
      const buffer = await bufferReady;
      // A batch already on its way would land after the erase and be stored again.
      await settled(buffer);
      let erased: ErasedEverything;
      try {
        erased = await transportRef.current.eraseEverything(
          confirmation,
          vaultNotes,
        );
      } catch (error) {
        if (error instanceof Unreachable) {
          // A server error or a dropped connection: the backend may have erased all of it, part of it or none.
          setBackend({ kind: "unreachable" });
          return {
            ok: false,
            problem:
              "The backend did not answer, so some or all of it may already be erased. Erasing again is safe.",
          };
        }
        if (error instanceof BackendRejected)
          return {
            ok: false,
            problem: `The backend did not erase: ${error.message}`,
          };
        throw error;
      }
      await buffer.ack(
        (await buffer.pending()).map((capture) => capture.messageId),
      );
      forgetLastSession();
      // As the page is now, not as it was when the erase started: the user may have left it or revoked an Approval.
      const privacyOpen = privacyRef.current;
      const eraseOpen = eraseRef.current !== undefined;
      clearSession();
      setSessions([]);
      setApprovals([]);
      setDisclosures([]);
      // A page still open stays on its result: the lists it showed are empty now, the tools always allowed are not.
      if (privacyOpen)
        setPrivacy({ ...privacyOpen, disclosures: [], error: undefined });
      // Erase stays on its result too, with its people list asked again, now empty.
      if (eraseOpen) {
        eraseOpenings.current += 1;
        setErase({ key: eraseOpenings.current, request: "" });
      }
      void openSession(false);
      erasedAll = true;
      return { ok: true, value: erased };
    } finally {
      erasingRef.current = false;
      // The captures held back while it ran are still here when it did not finish: send them now, not at the next one.
      if (!erasedAll) void runDrain();
    }
  }

  async function onRevokeStanding(standingId: string) {
    try {
      await transportRef.current.revokeStandingApproval(standingId);
      setPrivacy(
        (current) =>
          current && {
            ...current,
            standing: current.standing.filter(
              (a) => a.standingId !== standingId,
            ),
            error: undefined,
          },
      );
    } catch (error) {
      if (error instanceof Unreachable) setBackend({ kind: "unreachable" });
      else if (!(error instanceof BackendRejected)) throw error;
      const text =
        error instanceof Unreachable
          ? "Backend unreachable. Nothing was revoked."
          : "The backend did not revoke it. Reopen Privacy to see what is still allowed.";
      setPrivacy((current) => current && { ...current, error: text });
    }
  }

  async function refreshCalendar() {
    transportRef.current.listCalendars().then(setCalendars, () => undefined);
    setCalendar(await transportRef.current.getCalendar());
  }

  /** A change in the Calendar tab (ADR 0076). The Agenda and the list of Calendars are read again after it. */
  async function calendarCall<T>(work: () => Promise<T>): Promise<Outcome<T>> {
    try {
      const value = await work();
      refreshCalendar().catch(() => undefined);
      return { ok: true, value };
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        return { ok: false, problem: "Backend unreachable. Nothing was changed." };
      }
      if (error instanceof BackendRejected) return { ok: false, problem: calendarProblem(error.code, error.message) };
      throw error;
    }
  }

  async function refreshModes() {
    try {
      const catalog = await transportRef.current.getModes();
      setModeCatalog(catalog);
      saveCachedCatalog(catalog);
    } catch (error) {
      if (!(error instanceof Unreachable || error instanceof BackendRejected))
        throw error;
    }
  }

  async function refreshAssistantName() {
    try {
      showAssistantName(await transportRef.current.getAssistantName());
    } catch (error) {
      if (!(error instanceof Unreachable || error instanceof BackendRejected))
        throw error;
    }
  }

  async function renameAssistant(name: string) {
    showAssistantName(await transportRef.current.renameAssistant(name));
  }

  /** The backend's name for the assistant; the Android app's Voice notes header shows it too. */
  function showAssistantName(name: string) {
    setAssistantName(name);
    android?.call("setAssistantName", name);
  }

  async function listModels() {
    setModels(await transportRef.current.listModels());
  }

  async function switchModel(name: string) {
    setModels(await transportRef.current.switchModel(name));
  }

  async function refreshHealth() {
    try {
      setHealth(await transportRef.current.getModelHealth());
    } catch (error) {
      // A backend without the endpoint, or one that did not answer, says nothing about memory.
      if (!(error instanceof Unreachable || error instanceof BackendRejected))
        throw error;
    }
  }

  useEffect(() => {
    void refreshHealth();
    const handle = setInterval(() => {
      if (document.visibilityState === "visible") void refreshHealth();
    }, MODEL_HEALTH_INTERVAL_MS);
    return () => clearInterval(handle);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** The user asks for the failed reply again (ADR 0052). Answered since, the failure simply goes. */
  async function retryFailed() {
    const sessionId = sessionIdRef.current;
    const turn = failed;
    if (!sessionId || !turn) return;
    try {
      await transportRef.current.retryReply(sessionId, turn.answers);
      setFailed(undefined);
      startPolling();
      void refreshHealth();
    } catch (error) {
      if (error instanceof Unreachable) {
        setBackend({ kind: "unreachable" });
        setFailed({
          ...turn,
          problem: "Backend unreachable. The reply was not asked for again.",
        });
      } else if (
        error instanceof BackendRejected &&
        error.code === "nothing-to-retry"
      ) {
        setFailed(undefined);
        void pollOnce();
      } else if (error instanceof BackendRejected) {
        setFailed({
          ...turn,
          problem: `The backend did not retry: ${error.message}`,
        });
      } else throw error;
    }
  }

  /**
   * The user stops the reply (PER-192). Every Message still unanswered leaves the indicator at once, so Stop also
   * clears an indicator that no running turn backs; the backend ends the model call and the batches queued behind it.
   */
  function cancelReply() {
    const sessionId = sessionIdRef.current;
    const answers = messages
      .filter((m) => m.role === "user" && m.status === "stored")
      .map((m) => m.messageId);
    setDraft(undefined);
    setFailed({ answers, failure: "CANCELLED" });
    if (sessionId)
      transportRef.current.cancelReply(sessionId).catch(() => undefined);
  }

  async function switchAndRetry(name: string) {
    const turn = failed;
    if (!turn) return;
    try {
      await switchModel(name);
    } catch (error) {
      setFailed({ ...turn, problem: modelProblem(error) });
      return;
    }
    await retryFailed();
  }

  // The model switcher shows the current model before it is opened; a backend that does not answer leaves it unknown.
  useEffect(() => {
    listModels().catch(() => undefined);
    void refreshAssistantName();
    void refreshModes();
    // eslint-disable-next-line react-hooks/exhaustive-deps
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
  if (import.meta.env.DEV)
    (window as DevWindow).__seedLongSession = seedLongSession;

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
  const pendingCount = messages.filter(
    (message) => message.role === "user" && message.status === "pending",
  ).length;
  // The pending count and the warning that the browser may drop pending messages wait a second, so an ordinary send does not flash them.
  const hasPending = pendingCount > 0;
  const [pendingSlow, setPendingSlow] = useState(false);
  useEffect(() => {
    if (!hasPending) {
      setPendingSlow(false);
      return;
    }
    const timer = setTimeout(() => setPendingSlow(true), 1000);
    return () => clearTimeout(timer);
  }, [hasPending]);

  // In the Android app: the voice notes on the phone, and the Session the backend stored the last one in (ADR 0044).
  const [subscribeAndroid, androidSnapshot] = androidStore(android);
  const androidState = useSyncExternalStore(
    subscribeAndroid,
    androidSnapshot,
    androidSnapshot,
  );
  const voiceNoteSession = storedVoiceNoteSession(androidState);

  // Text another app shared to the Android app: it goes into the composer of a new Session, for the user to send.
  // Not while a capture is pending, which belongs to the Session on screen, nor before the cold open's Session is.
  const shared = androidState?.shared;
  const [offered, setOffered] = useState<
    { key: number; text: string } | undefined
  >(undefined);
  const takenShared = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (shared === undefined) takenShared.current = undefined;
    if (
      !android ||
      !started ||
      shared === undefined ||
      takenShared.current === shared ||
      pendingCount > 0
    )
      return;
    takenShared.current = shared;
    android.call("takeShared");
    const offer = () => setOffered({ key: Date.now(), text: shared });
    if (messages.length > 0) void startSession(false).then(offer);
    else offer();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shared, pendingCount, started]);

  // A new build of the client is cached behind this one (update.ts): load it at a moment that costs the user nothing.
  const updateReady = useSyncExternalStore(
    subscribeClientUpdate,
    clientUpdateReady,
    () => false,
  );
  const interacted = useRef(false);
  // Typing outside the composer (Settings, a rename, a reason): the composer tells its own text, which a send clears.
  const edited = useRef(false);
  useEffect(() => {
    const touched = () => {
      interacted.current = true;
    };
    const typed = (event: Event) => {
      if (
        !(
          event.target instanceof Element &&
          event.target.closest("form.composer")
        )
      )
        edited.current = true;
    };
    window.addEventListener("pointerdown", touched);
    window.addEventListener("keydown", touched);
    window.addEventListener("input", typed);
    return () => {
      window.removeEventListener("pointerdown", touched);
      window.removeEventListener("keydown", touched);
      window.removeEventListener("input", typed);
    };
  }, []);
  useEffect(() => {
    const consider = () => {
      const moment = {
        ready: updateReady,
        composerHasText,
        edited: edited.current,
        busy: replyActive || pendingCount > 0,
        hidden: document.visibilityState === "hidden",
        interacted: interacted.current,
      };
      if (shouldLoadUpdate(moment)) window.location.reload();
    };
    consider();
    document.addEventListener("visibilitychange", consider);
    return () => document.removeEventListener("visibilitychange", consider);
  }, [updateReady, composerHasText, replyActive, pendingCount]);
  const firstMessage = messages[0];
  // The poll stops at the reply, before Extraction names the Session; the session list catches up.
  const listed = sessions.find(
    (session) => session.sessionId === sessionIdRef.current,
  );
  const sessionTitle = firstMessage
    ? sessionLabel(
        { title: title ?? listed?.title, thread: thread ?? listed?.thread },
        firstMessage.authoredAt,
      )
    : "New session";
  const sentByReply = disclosuresByReply(disclosures);
  const askedElsewhere = waitingElsewhere(approvals, streamedSession);
  const byId = new Map(messages.map((message) => [message.messageId, message]));
  // The first render of a Session records what it opened with; what arrives after it is new.
  if (seenAtOpen.current === undefined) seenAtOpen.current = new Set(messages.map((message) => message.messageId));
  const seen = seenAtOpen.current;
  const attachedMailId = sessionMail?.mailId;
  const mode = composerMode(
    heldMode(heldModes, currentHoldKeys()),
    messages,
    modeCatalog,
  );
  const modeSwitched = modeChanges(messages, modeCatalog);
  const lastReply = [...messages]
    .reverse()
    .find((message) => message.role === "assistant");
  const streaming = showsDraft(draft, messages) && !draft.done;
  const reactor = deriveReactorState({
    unreachable: backend.kind === "unreachable",
    awaitingApproval,
    streaming,
    replying: replyActive,
    composerHasText,
    posture,
  });
  const flow = draft?.text.length ?? 0;
  const sessionDisclosures = disclosures
    .filter((disclosure) => disclosure.sessionId === streamedSession)
    .reverse();

  /*
   * The dock (notices and composer) moves between mid-height and the bottom
   * edge when the cold open starts or ends. The layout changes at once; the
   * dock then slides from its old place to its new one on transform. Its
   * layout top (offsetTop: no transform, so neither the slide nor an entry
   * animation shifts it) is measured when the dock, its column or the
   * transcript resizes and when the visual viewport does (a phone keyboard),
   * so the start point is current without a layout read on every render.
   */
  const dockRef = useRef<HTMLDivElement>(null);
  const dockTop = useRef<number | undefined>(undefined);
  const dockMove = useRef<Animation | undefined>(undefined);
  const dockCentred = useRef(composerCentred);
  useEffect(() => {
    const dock = dockRef.current;
    if (!dock) return;
    const measure = () => {
      dockTop.current = dock.offsetTop;
    };
    measure();
    const observer = typeof ResizeObserver === "undefined" ? undefined : new ResizeObserver(measure);
    // The transcript above it too: at the cold open its content's height sets where the dock sits.
    for (const box of [dock, dock.parentElement, dock.previousElementSibling]) if (box) observer?.observe(box);
    const viewport = window.visualViewport;
    viewport?.addEventListener("resize", measure);
    return () => {
      observer?.disconnect();
      viewport?.removeEventListener("resize", measure);
    };
  }, []);
  useLayoutEffect(() => {
    const dock = dockRef.current;
    if (!dock || dockCentred.current === composerCentred) return;
    dockCentred.current = composerCentred;
    const from = dockTop.current;
    dockMove.current?.cancel();
    dockMove.current = undefined;
    const top = dock.offsetTop;
    dockTop.current = top;
    if (from === undefined || from === top || prefersReducedMotion()) return;
    dockMove.current = dock.animate?.([{ transform: `translateY(${from - top}px)` }, { transform: "none" }], {
      duration: motionToken("--dur-slow"),
      easing: motionToken("--ease-out"),
    });
  }, [composerCentred]);

  const replyingSession = replyActive ? streamedSession : undefined;
  // A user with Sessions from before today is past the first run: the cold open leaves Start onboarding to the palette.
  const usedBeforeToday = sessions.some((session) => new Date(session.openedAt) < new Date(new Date().setHours(0, 0, 0, 0)));
  const waitingSessions = new Set(
    approvals
      .filter((card) => !card.outcome && !answering.has(card.request.approvalId))
      .map((card) => card.request.sessionId),
  );
  const sessionItems = sessionList(sessions, sessionIdRef.current, {
    now: Date.now(),
    busy: new Set(replyingSession ? [...waitingSessions, replyingSession] : waitingSessions),
    choices: settleChoices,
  });

  function settleSession(sessionId: SessionId, settled: boolean) {
    const lastActivityAt = sessions.find(
      (session) => session.sessionId === sessionId,
    )?.lastActivityAt;
    if (!lastActivityAt) return;
    const next = { ...settleChoices, [sessionId]: { lastActivityAt, settled } };
    setSettleChoices(next);
    saveSettleChoices(next);
    // As a close: a settle has an Undo for CLOSE_UNDO_MS, which puts back the choices as they were.
    clearTimeout(settleTimer.current);
    setSettling(settled ? settleChoices : undefined);
    if (settled) {
      announce("Session settled.");
      settleTimer.current = setTimeout(() => setSettling(undefined), CLOSE_UNDO_MS);
    }
  }

  function undoSettle() {
    if (!settling) return;
    clearTimeout(settleTimer.current);
    setSettleChoices(settling);
    saveSettleChoices(settling);
    setSettling(undefined);
  }

  /** A view row or G sequence: whatever opens, the Sessions drawer closes, as a phone would otherwise keep it over the view. */
  function navigate(toggle: () => unknown) {
    return () => {
      setSessionsOpen(false);
      void toggle();
    };
  }

  /** The views a Feature opens from the menu (ADR 0084): whether each is open, and its toggle. */
  const featureViews: Record<FeatureViewId, [open: boolean, toggle: () => void]> = {
    scheduled: [scheduledOpen, onToggleScheduled],
  };

  /** The view of a G sequence, opened unless it already is: the keys go to a view, never away from it. */
  function goTo(view: GoView) {
    const views: Record<GoView, [boolean, () => unknown]> = {
      mail: [mail, onToggleMail],
      tasks: [tasksOpen, onToggleTasks],
      calendar: [calendarOpen, onToggleCalendar],
      // Off, the Feature has no row in the menu, and its keys open nothing.
      scheduled: [scheduledOpen || !scheduledOn, onToggleScheduled],
      notebook: [notebook !== undefined, onToggleNotebook],
      settings: [settings !== undefined, onToggleSettings],
      features: [featuresOpen, onToggleFeatures],
      audit: [audit !== undefined, onToggleAudit],
      privacy: [privacy !== undefined, onTogglePrivacy],
    };
    const [open, toggle] = views[view];
    if (!open) navigate(toggle)();
  }

  /** "/": the composer, back on the Session when a view hides it. */
  function focusComposer() {
    const field = () => dockRef.current?.querySelector("textarea");
    if (!pageOpen) return field()?.focus();
    onShowSession();
    requestAnimationFrame(() => field()?.focus());
  }

  const sessionsPanel = (className: string, id?: string) => (
    <ShortcutHints.Provider value={shortcutHints}>
      <SessionsPanel
        sessions={sessionItems}
        replyingSession={replyingSession}
        waitingSessions={waitingSessions}
        onSettleSession={settleSession}
        onShowSession={onShowSession}
        onSelectSession={
          pendingCount === 0
            ? (sessionId) => void selectSession(sessionId)
            : undefined
        }
        onNewSession={
          pendingCount === 0 ? () => void startSession(false) : undefined
        }
        onRecordVoiceNote={
          android
            ? () => android.call("recordVoiceNote", reactorPlace())
            : undefined
        }
        voiceNotesNeedUser={voiceNotesNeedingUser(androidState)}
        onOpenPalette={() => {
          setSessionsOpen(false);
          setPaletteOpen(true);
        }}
        onCloseSession={
          sessionIdRef.current && pendingCount === 0
            ? onCloseSession
            : undefined
        }
        onToggleMail={navigate(onToggleMail)}
        mailOpen={mail}
        onToggleTasks={navigate(onToggleTasks)}
        tasksOpen={tasksOpen}
        onToggleCalendar={navigate(onToggleCalendar)}
        calendarOpen={calendarOpen}
        featureRows={menu.map((row) => ({ ...row, current: featureViews[row.view][0], onClick: navigate(featureViews[row.view][1]) }))}
        onToggleNotebook={navigate(onToggleNotebook)}
        notebookOpen={notebook !== undefined}
        onToggleAudit={navigate(onToggleAudit)}
        auditOpen={audit !== undefined}
        onTogglePrivacy={navigate(onTogglePrivacy)}
        privacyOpen={privacy !== undefined}
        onToggleErase={navigate(onToggleErase)}
        eraseOpen={erase !== undefined}
        onToggleFeatures={navigate(onToggleFeatures)}
        featuresOpen={featuresOpen}
        onToggleSettings={navigate(onToggleSettings)}
        settingsOpen={settings !== undefined}
        chatShown={!pageOpen}
        closingSession={closingSession}
        id={id}
        viewError={viewError}
        className={className}
      />
    </ShortcutHints.Provider>
  );

  function showListedSession({ sessionId, current }: SessionListItem) {
    if (current || !sessionId) onShowSession();
    else if (pendingCount === 0) void selectSession(sessionId);
  }

  function jumpToSession(jump: SessionJump) {
    const list = sessionItems.filter((item) => !item.settled);
    const target = jumpTarget(
      jump,
      list.findIndex((item) => item.current),
      list.length,
    );
    if (target !== undefined) showListedSession(list[target]!);
  }

  function onMenuCommand(command: MenuCommand) {
    if (command === "palette") {
      setPaletteOpen((open) => !open);
      return;
    }
    setPaletteOpen(false);
    if (command === "new-chat" && pendingCount === 0) void startSession(false);
    else if (command === "mail") onToggleMail();
    else if (command === "calendar") onToggleCalendar();
    else if (command === "tasks") onToggleTasks();
    else if (command === "notebook") void onToggleNotebook();
    else if (command === "settings") void onToggleSettings();
  }

  // Assigned each render, so the listeners below, added once, see the current Session list and pending count.
  const shortcuts = useRef({ onMenuCommand, jumpToSession, goTo, focusComposer, viewOpen: pageOpen });
  shortcuts.current = { onMenuCommand, jumpToSession, goTo, focusComposer, viewOpen: pageOpen };
  useEffect(() => {
    // When the last lone G was pressed, for the letter after it.
    let gAt = -Infinity;
    const onCommand = (event: Event) =>
      shortcuts.current.onMenuCommand(
        (event as CustomEvent<MenuCommand>).detail,
      );
    const onKey = (event: KeyboardEvent) => {
      // The desktop menu sends its own keys as a SHORTCUT_EVENT; Tasks is not on it.
      const command = menuShortcut(event);
      if (command && (command === "tasks" || !("desktop" in document.documentElement.dataset))) {
        event.preventDefault();
        shortcuts.current.onMenuCommand(command);
        return;
      }
      if (!event.defaultPrevented && !typingIn(event.target) && !document.querySelector("dialog[open]")) {
        const step = keySequence(event, event.timeStamp - gAt < SEQUENCE_MS);
        gAt = step === "g" ? event.timeStamp : -Infinity;
        // "/" goes to the composer from the chat only: inside a view it is the view's key, as Mail's search.
        if (step === "composer" && !shortcuts.current.viewOpen) {
          event.preventDefault();
          shortcuts.current.focusComposer();
          return;
        }
        // G and its letter are taken here, so a view's single keys (an Inbox run's S) skip them.
        if (step === "g") event.preventDefault();
        else if (step && step !== "composer") {
          event.preventDefault();
          shortcuts.current.goTo(step);
          return;
        }
      }
      const jump = sessionJump(event);
      if (jump === undefined) return;
      event.preventDefault();
      setPaletteOpen(false);
      shortcuts.current.jumpToSession(jump);
    };
    window.addEventListener(SHORTCUT_EVENT, onCommand);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener(SHORTCUT_EVENT, onCommand);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  /** What the ⌘K palette lists: the chat actions, the views, the recent Sessions, the Modes, then theme and model. */
  function paletteCommands(): Command[] {
    const listed = sessionItems.slice(0, 12);
    return [
      {
        id: "new-session",
        group: "Session",
        label: "New session",
        shortcut: desktop ? keysLabel("N") : undefined,
        disabled: pendingCount > 0,
        run: () => void startSession(false),
      },
      {
        id: "close-session",
        group: "Session",
        label: "Close session",
        disabled: !sessionIdRef.current || pendingCount > 0,
        run: onCloseSession,
      },
      {
        id: "onboarding",
        group: "Session",
        label: "Start onboarding",
        run: () => void startSession(true),
      },
      {
        id: "mail",
        group: "Views",
        label: "Mail",
        shortcut: desktop ? keysLabel("M", true) : goLabel("mail"),
        run: onToggleMail,
      },
      {
        id: "tasks",
        group: "Views",
        label: "Tasks",
        shortcut: desktop ? keysLabel("T", true) : goLabel("tasks"),
        run: onToggleTasks,
      },
      {
        id: "calendar",
        group: "Views",
        label: "Calendar",
        shortcut: desktop ? keysLabel("C", true) : goLabel("calendar"),
        run: onToggleCalendar,
      },
      ...menu.map((row) => ({
        id: row.view,
        group: "Views",
        label: row.label,
        shortcut: goLabel(row.view),
        run: featureViews[row.view][1],
      })),
      {
        id: "notebook",
        group: "Views",
        label: "Notebook",
        shortcut: desktop ? keysLabel("N", true) : goLabel("notebook"),
        run: () => void onToggleNotebook(),
      },
      {
        id: "audit",
        group: "Views",
        label: "Audit",
        shortcut: goLabel("audit"),
        run: () => void onToggleAudit(),
      },
      {
        id: "privacy",
        group: "Views",
        label: "Privacy",
        shortcut: goLabel("privacy"),
        run: () => void onTogglePrivacy(),
      },
      { id: "erase", group: "Views", label: "Erase", run: onToggleErase },
      {
        id: "features",
        group: "Views",
        label: "Features",
        shortcut: goLabel("features"),
        run: onToggleFeatures,
      },
      {
        id: "settings",
        group: "Views",
        label: "Settings",
        shortcut: desktop ? keysLabel(",") : goLabel("settings"),
        run: () => void onToggleSettings(),
      },
      ...listed.map((item, index) => ({
        id: `session-${item.sessionId ?? "new"}`,
        group: "Sessions",
        label: item.label,
        shortcut:
          desktop && !item.settled && index < 9
            ? keysLabel(String(index + 1))
            : undefined,
        disabled: !item.current && pendingCount > 0,
        // On screen already: found by a search, not listed before one.
        searchOnly: item.current,
        run: () => showListedSession(item),
      })),
      ...menuModes(modeCatalog).map((info) => ({
        id: `mode-${info.id}`,
        group: "Mode",
        label: info.name,
        keywords: `Mode: ${info.name}`,
        shortcut: `/${info.command}`,
        current: info.id === mode,
        run: () => onModeChange(info.id),
      })),
      ...THEMES.map((name) => ({
        id: `theme-${name}`,
        group: "Appearance & model",
        label: `Theme: ${THEME_LABELS[name]}`,
        current: name === theme,
        run: () => setTheme(name),
      })),
      ...(models?.available ?? []).map((name) => ({
        id: `model-${name}`,
        group: "Appearance & model",
        label: `Model: ${name}`,
        current: name === models?.current,
        run: () =>
          void switchModel(name).catch((error: unknown) =>
            setViewError(modelProblem(error)),
          ),
      })),
    ];
  }

  function closeDrawers() {
    setSessionsOpen(false);
    setTelemetryOpen(false);
  }

  // A drawer shows only below the width its rail takes over at.
  const sessionsDrawer = usePresence(sessionsOpen && !isMd);
  const telemetryDrawer = usePresence(telemetryOpen && !isLg);
  const palette = usePresence(paletteOpen);
  const drawerShown =
    sessionsOpen && !isMd ? SESSIONS_DRAWER : telemetryOpen && !isLg ? TELEMETRY_DRAWER : undefined;
  const drawerRowRef = useRef<HTMLDivElement>(null);
  // An open drawer is modal: the focus moves into it and stays there, the page behind is inert, and on closing the
  // focus returns to the drawer's toggle in the header.
  useEffect(() => {
    if (!drawerShown) return;
    const drawer = document.getElementById(drawerShown);
    const row = drawerRowRef.current;
    if (!drawer || !row) return;
    const behind = [
      document.querySelector<HTMLElement>(".hud-header"),
      ...[...row.children].filter((el) => !el.matches(".drawer, .drawer-scrim")),
    ].filter((el): el is HTMLElement => el instanceof HTMLElement);
    for (const el of behind) el.inert = true;
    const focusables = () =>
      [...drawer.querySelectorAll<HTMLElement>("button, [href], input, select, textarea, [tabindex]")].filter(
        (el) => !el.matches(":disabled, [tabindex='-1']") && !el.closest("[inert]") && el.getClientRects().length > 0,
      );
    const first = focusables()[0];
    if (first) first.focus();
    else {
      drawer.tabIndex = -1;
      drawer.focus();
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Tab") return;
      const list = focusables();
      if (list.length === 0) return event.preventDefault();
      const at = list.indexOf(document.activeElement as HTMLElement);
      if (event.shiftKey ? at <= 0 : at === list.length - 1) {
        event.preventDefault();
        list[event.shiftKey ? list.length - 1 : 0]!.focus();
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      for (const el of behind) el.inert = false;
      // Unless the drawer handed the focus on, as to the Notebook heading of an address.
      const focus = document.activeElement;
      if (!focus || focus === document.body || drawer.contains(focus))
        document.querySelector<HTMLElement>(`[data-drawer-toggle="${drawerShown}"]`)?.focus();
    };
  }, [drawerShown]);

  useEffect(() => {
    if (!sessionsOpen && !telemetryOpen) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) closeDrawers();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sessionsOpen, telemetryOpen]);

  const telemetry = (className: string, id?: string) => (
    <Telemetry
      id={id}
      posture={posture}
      backend={backend}
      models={models}
      memory={health}
      sessionId={streamedSession}
      persistence={persistence}
      pendingCount={pendingCount}
      stats={stats}
      hasReply={!!lastReply}
      facts={lastReply?.recalled ?? []}
      disclosures={sessionDisclosures}
      calendar={calendar}
      calendars={calendars}
      className={className}
    />
  );

  return (
    <AssistantName.Provider value={assistantName}>
      <Announce.Provider value={announce}>
        <div className="app flex flex-col text-ink" data-reactor-state={reactor} data-view-open={pageOpen || undefined}>
          <div aria-hidden="true" className="hud-backdrop" />
          <a
            href="#main"
            // Not the address: a hash the routes do not know would close a routed view.
            onClick={(event) => {
              event.preventDefault();
              transcriptRef.current?.focus();
            }}
            className="hud-button skip-link"
          >
            Skip to content
          </a>
          <Header
            title={sessionTitle}
            view={viewKey && VIEW_NAMES[viewKey]}
            sessionsDrawerId={SESSIONS_DRAWER}
            telemetryDrawerId={TELEMETRY_DRAWER}
            showReactor={!isColdOpen}
            reactor={reactor}
            flow={flow}
            tokensPerSecond={stats?.tokensPerSecond ?? 0}
            backend={backend}
            pendingCount={pendingCount}
            memory={health}
            theme={theme}
            onThemeChange={setTheme}
            sessionsOpen={sessionsOpen}
            onToggleSessions={() => {
              setTelemetryOpen(false);
              setSessionsOpen((open) => !open);
            }}
            telemetryOpen={telemetryOpen}
            onToggleTelemetry={() => {
              setSessionsOpen(false);
              setTelemetryOpen((open) => !open);
            }}
            settingsOpen={settings !== undefined}
            onToggleSettings={() => void onToggleSettings()}
            onShowSession={focusComposer}
          />
          <div
            ref={drawerRowRef}
            className="relative flex min-h-0 flex-1"
            onAnimationEnd={(event) => {
              const id = (event.target as HTMLElement).id;
              if (id === SESSIONS_DRAWER) sessionsDrawer.done();
              else if (id === TELEMETRY_DRAWER) telemetryDrawer.done();
            }}
          >
            {sessionsPanel("hidden w-68 flex-none border-r md:flex")}
            <div className="relative flex min-w-0 flex-1 flex-col">
              <main
                id="main"
                tabIndex={-1}
                ref={transcriptRef}
                onScroll={onTranscriptScroll}
                className={`relative flex min-h-0 flex-col overflow-y-auto ${composerCentred ? "flex-auto" : "flex-1"}`}
              >
                {scheduledOpen ? (
                  <ScheduledView
                    feature={scheduledFeature}
                    onRetry={async () => void (await featureActions.onList())}
                    onSave={(values) => featureActions.onSave(SCHEDULED_TASKS, values)}
                    onAction={(action) => featureActions.onAction(SCHEDULED_TASKS, action.id, action.argument)}
                    onTurnOn={() => featureActions.onSwitch(SCHEDULED_TASKS, true, false)}
                    onOpenFeature={() => openFeature(SCHEDULED_TASKS)}
                  />
                ) : featuresOpen ? (
                  <FeaturesView actions={featureActions} openId={featureShown} sections={{ calendar: <CalendarAddresses actions={calendarAddressActions} /> }} />
                ) : settings !== undefined ? (
                  <SettingsView
                    view={settings.view}
                    loadError={settings.error}
                    onSave={(values) =>
                      harnessCall(() => transportRef.current.saveHarness(values))
                    }
                    onReset={() =>
                      harnessCall(() => transportRef.current.resetHarness())
                    }
                    onRenameAssistant={renameAssistant}
                    model={{ models, onList: listModels, onSwitch: switchModel }}
                    modes={modeActions}
                    phone={
                      android && (
                        <PhoneSettingsSection
                          app={android}
                          laptop={laptopTranscription}
                        />
                      )
                    }
                    sync={syncActions}
                  />
                ) : mail ? (
                  <MailView
                    onOpenFeature={(id) => {
                      onToggleFeatures();
                      setFeatureShown(id);
                    }}
                    onLabels={onMailLabels}
                    onList={onMailList}
                    onDrafts={onMailDrafts}
                    onGet={onMailGet}
                    assist={mailAssist}
                    onAct={onMailAct}
                    run={mailRun}
                    openId={route && "mail" in route ? route.mail : undefined}
                    onOpenId={onMailOpenId}
                    openQuery={route && "search" in route ? route.search : undefined}
                    related={mailRelated}
                  />
                ) : tasksOpen ? (
                  <TasksView
                    openId={route && "task" in route ? route.task : undefined}
                    names={extensionNames}
                    onListProjects={() =>
                      taskCall(() => transportRef.current.listProjects())
                    }
                    onCreateProject={(title, description) =>
                      taskCall(() =>
                        transportRef.current.createProject(title, description),
                      )
                    }
                    onMoveProject={(projectId, position) =>
                      taskCall(() =>
                        transportRef.current.moveProject(projectId, position),
                      )
                    }
                    onListTasks={() =>
                      taskCall(() => transportRef.current.listTasks())
                    }
                    onCreateTask={(projectId, title, description, due) =>
                      taskCall(() =>
                        transportRef.current.createTask(
                          projectId,
                          title,
                          description,
                          due,
                        ),
                      )
                    }
                    onMoveTask={(taskId, position) =>
                      taskCall(() =>
                        transportRef.current.moveTask(taskId, position),
                      )
                    }
                    onAssignTask={(taskId, projectId) =>
                      taskCall(() =>
                        transportRef.current.assignTask(taskId, projectId),
                      )
                    }
                    onEditProject={(projectId, title, description) =>
                      taskCall(() =>
                        transportRef.current.editProject(
                          projectId,
                          title,
                          description,
                        ),
                      )
                    }
                    onDeleteProject={(projectId) =>
                      taskCall(() =>
                        transportRef.current.deleteProject(projectId),
                      )
                    }
                    onEditTask={(taskId, title, description, due, base) =>
                      taskCall(() =>
                        transportRef.current.editTask(
                          taskId,
                          title,
                          description,
                          due,
                          base,
                        ),
                      )
                    }
                    onDeleteTask={(taskId) =>
                      taskCall(() => transportRef.current.deleteTask(taskId))
                    }
                    onSetTaskDone={(taskId, done) =>
                      taskCall(() =>
                        transportRef.current.setTaskDone(taskId, done),
                      )
                    }
                    onListArchivedTasks={() =>
                      taskCall(() => transportRef.current.listArchivedTasks())
                    }
                    onArchiveProject={(projectId, archived) =>
                      taskCall(() =>
                        transportRef.current.archiveProject(projectId, archived),
                      )
                    }
                    onListSubtasks={() =>
                      taskCall(() => transportRef.current.listSubtasks())
                    }
                    onCreateSubtask={(taskId, title, description, due) =>
                      taskCall(() =>
                        transportRef.current.createSubtask(
                          taskId,
                          title,
                          description,
                          due,
                        ),
                      )
                    }
                    onEditSubtask={(subtaskId, title, description, due, base) =>
                      taskCall(() =>
                        transportRef.current.editSubtask(
                          subtaskId,
                          title,
                          description,
                          due,
                          base,
                        ),
                      )
                    }
                    onDismissReplaced={(taskId) =>
                      taskCall(() =>
                        transportRef.current.dismissReplacedTask(taskId),
                      )
                    }
                    onDismissReplacedSubtask={(subtaskId) =>
                      taskCall(() =>
                        transportRef.current.dismissReplacedSubtask(subtaskId),
                      )
                    }
                    onSetSubtaskDone={(subtaskId, done) =>
                      taskCall(() =>
                        transportRef.current.setSubtaskDone(subtaskId, done),
                      )
                    }
                    onMoveSubtask={(subtaskId, position) =>
                      taskCall(() =>
                        transportRef.current.moveSubtask(subtaskId, position),
                      )
                    }
                    onDeleteSubtask={(subtaskId) =>
                      taskCall(() =>
                        transportRef.current.deleteSubtask(subtaskId),
                      )
                    }
                  />
                ) : calendarOpen ? (
                  <Suspense
                    fallback={
                      <div className="page-wide">
                        <p role="status" aria-busy="true" className="m-0 flex items-center gap-2 p-4 text-sm text-muted">
                          <span aria-hidden="true" className="skeleton h-2 w-16" />
                          Loading the calendar…
                        </p>
                      </div>
                    }
                  >
                    <CalendarView calendars={calendars} actions={calendarActions} />
                  </Suspense>
                ) : erase !== undefined ? (
                  <>
                    <EraseView
                      key={erase.key}
                      initialRequest={erase.request}
                      onFind={findFacts}
                      onErase={eraseFacts}
                    />
                    <RelationsView
                      key={`people-${erase.key}`}
                      onList={() =>
                        relationCall(() => transportRef.current.listRelations())
                      }
                      onHeld={(relationId) =>
                        relationCall(() =>
                          transportRef.current.relationFacts(relationId),
                        )
                      }
                      onEraseRelation={(relationId, factIds) =>
                        relationCall(
                          () =>
                            transportRef.current.eraseRelation(
                              relationId,
                              factIds,
                            ),
                          true,
                        )
                      }
                      onUnlink={(factId) =>
                        relationCall(
                          () => transportRef.current.eraseFacts([factId]),
                          true,
                        )
                      }
                      onRename={(relationId, name) =>
                        relationCall(() =>
                          transportRef.current.renameRelation(relationId, name),
                        )
                      }
                      onAddAddress={(relationId, address) =>
                        relationCall(() =>
                          transportRef.current.addRelationAddress(relationId, address),
                        )
                      }
                      onRemoveAddress={(relationId, address) =>
                        relationCall(() =>
                          transportRef.current.removeRelationAddress(relationId, address),
                        )
                      }
                    />
                    {/* No key: a new erase.key after Erase everything renews the lists above, and its result stays. */}
                    <EraseEverything onErase={eraseEverything} />
                  </>
                ) : privacy !== undefined ? (
                  <PrivacyView
                    disclosures={privacy.disclosures}
                    standing={privacy.standing}
                    error={privacy.error}
                    onRevoke={(id) => void onRevokeStanding(id)}
                    onErase={(id) => void onEraseDisclosure(id)}
                    onOpenErase={onToggleErase}
                    onListFeatures={featureActions.onList}
                  />
                ) : audit !== undefined ? (
                  <AuditView pages={audit} />
                ) : notebook !== undefined ? (
                  <article ref={notebookRef} aria-labelledby="view-title-notebook" className="page">
                    <div className="view-head">
                      <h2 id="view-title-notebook" className="page-heading page-heading-repeat">
                        Notebook
                      </h2>
                    </div>
                    <div className="prose-hud leading-relaxed break-words text-ink">
                      <NotebookPages notebook={notebook} />
                    </div>
                  </article>
                ) : isColdOpen ? (
                  <ColdOpen
                    reactor={reactor}
                    onStarter={(text) => setOffered({ key: Date.now(), text })}
                    onStartOnboarding={() => void startSession(true)}
                    showOnboarding={!usedBeforeToday}
                    menuHint={!viewSeen}
                  />
                ) : (
                  <div
                    role="log"
                    aria-live="polite"
                    aria-relevant="additions"
                    aria-label="Transcript"
                    className="transcript mx-auto flex w-full max-w-[68ch] flex-col gap-5 px-4 py-5"
                  >
                    {messages.map((message, index) =>
                      message.role === "assistant" ? (
                        <Fragment key={message.messageId}>
                          <Reply
                            message={message}
                            isNew={!seen.has(message.messageId)}
                            // The message directly above needs no "reply to": the order says it.
                            answered={(message.answers ?? [])
                              .filter((id) => id !== messages[index - 1]?.messageId)
                              .flatMap((id) => byId.get(id) ?? [])}
                            disclosures={sentByReply.get(message.messageId)}
                          />
                          <ReplyLinks links={message.links ?? []} />
                          {sessionMail && index === 0 && (
                            <AttachedMail
                              mailId={sessionMail.mailId}
                              onRemove={removeSessionMail}
                            />
                          )}
                          {attachedMailId !== undefined && index > 0 && (
                            <UseAsDraft
                              hasDraft={() => hasMailDraft(attachedMailId)}
                              onSave={() =>
                                saveReplyAsDraft(attachedMailId, message.text)
                              }
                            />
                          )}
                        </Fragment>
                      ) : (
                        <Utterance
                          key={message.messageId}
                          message={message}
                          isNew={!seen.has(message.messageId)}
                          interrupted={
                            message.interrupted ||
                            (failed?.failure === "CANCELLED" && failedIds.has(message.messageId))
                          }
                          showMode={modeSwitched.has(message.messageId)}
                          catalog={modeCatalog}
                        />
                      ),
                    )}
                    {groupCards(
                      approvals.filter(
                        (card) => card.request.sessionId === streamedSession,
                      ),
                    ).map(([card, ...rest]) =>
                      rest.length === 0 ? (
                        <ApprovalCard
                          key={card!.request.approvalId}
                          card={card!}
                          onAnswer={(choice, reason) =>
                            onAnswerApproval(
                              card!.request.approvalId,
                              choice,
                              reason,
                            )
                          }
                        />
                      ) : (
                        <ApprovalGroupCard
                          key={card!.request.group}
                          cards={[card!, ...rest]}
                          onAnswer={onAnswerApproval}
                        />
                      ),
                    )}
                    <ReplyIndicator active={replyActive} streaming={streaming} />
                    {showsDraft(draft, messages) && <DraftReply key={draft.answers.join("-")} draft={draft} />}
                    {failedShown && failed && failed.failure !== "CANCELLED" && (
                      <FailedReply
                        failure={failed.failure}
                        shortfall={failed.shortfall}
                        problem={failed.problem}
                        onRetry={retryFailed}
                        onSwitchAndRetry={switchAndRetry}
                      />
                    )}
                  </div>
                )}
              </main>
              <div ref={dockRef} className="dock relative z-10 flex-none">
                {unseen && !pageOpen && !isColdOpen && (
                  <button type="button" onClick={showLatest} className="new-reply-chip hud-button">
                    <span aria-hidden="true">↓</span> New reply
                  </button>
                )}
                <div className="notices space-y-1 px-4 pb-1 empty:hidden">
                  {/* Said through the app's status region (announce), which a toast that mounts with its text is not. */}
                  {closingSession && (
                    <p className="m-0 flex items-center gap-3 text-ink">
                      Session closed.
                      <button type="button" className="hud-button" onClick={undoClose}>
                        Undo
                      </button>
                    </p>
                  )}
                  {settling && (
                    <p className="m-0 flex items-center gap-3 text-ink">
                      Session settled.
                      <button type="button" className="hud-button" onClick={undoSettle}>
                        Undo
                      </button>
                    </p>
                  )}
                  {stats && !pageOpen && (
                    <div className="lg:hidden">
                      <Meters stats={stats} />
                    </div>
                  )}
                  {pendingSlow && !persistenceKept(persistence) && (
                    <p className="m-0">
                      The browser may clear pending messages before they send.
                    </p>
                  )}
                  {bufferFull && (
                    <p role="alert" className="notice-danger m-0">
                      Buffer full. Nothing new is captured until the backend takes
                      the pending captures.
                    </p>
                  )}
                  {askedElsewhere[0] && (
                    <p className="notice-warn m-0">
                      {askedElsewhere.length === 1
                        ? "A request is"
                        : `${askedElsewhere.length} requests are`}{" "}
                      waiting for your answer in another Session.{" "}
                      <button
                        type="button"
                        onClick={() =>
                          void selectSession(askedElsewhere[0]!.request.sessionId)
                        }
                        className="cursor-pointer border-0 bg-transparent p-0 font-semibold text-warn underline underline-offset-2"
                      >
                        Open that Session
                      </button>
                    </p>
                  )}
                  {android &&
                    voiceNoteSession &&
                    voiceNoteSession !== streamedSession && (
                      <p className="m-0">
                        Your voice note is in a new Session.{" "}
                        <button
                          type="button"
                          disabled={pendingCount > 0}
                          onClick={() => {
                            android.call("dismissVoiceNotes");
                            void selectSession(voiceNoteSession);
                          }}
                          className="cursor-pointer border-0 bg-transparent p-0 font-semibold text-accent underline underline-offset-2 disabled:cursor-default disabled:opacity-50"
                        >
                          Open that Session
                        </button>{" "}
                        <button
                          type="button"
                          onClick={() => android.call("dismissVoiceNotes")}
                          className="cursor-pointer border-0 bg-transparent p-0 text-muted underline underline-offset-2"
                        >
                          Dismiss
                        </button>
                      </p>
                    )}
                  {/* The backend's state is the header ticker's; the dock says only what waits to be sent. */}
                  {pendingSlow && (
                    <p className="m-0">
                      <span className="text-pending">{pendingCount} pending</span>
                    </p>
                  )}
                </div>
                {/* Messages belong to a Session: the Notebook and Audit have no composer. Hidden, not unmounted, so a draft survives. */}
                <div hidden={pageOpen}>
                  <Composer
                    onCapture={onCapture}
                    onUpload={(a) => transportRef.current.uploadAttachment(a)}
                    mode={mode}
                    catalog={modeCatalog}
                    onModeChange={onModeChange}
                    autoFocus={isColdOpen}
                    onHasTextChange={setComposerHasText}
                    offered={offered}
                    transcribe={dictation ? transcribeSpeech : undefined}
                    replying={replyActive || streaming}
                    onCancel={cancelReply}
                  />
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
                className={`min-h-0 grow-0 ${composerCentred ? "shrink-1000 basis-[calc(50%-3rem)]" : "basis-0"}`}
              />
            </div>
            {isLg && !pageOpen && telemetry("w-76 flex-none border-l flex")}
            {(sessionsDrawer.mounted || telemetryDrawer.mounted) && (
              <div
                aria-hidden="true"
                className={`drawer-scrim ${sessionsDrawer.mounted ? "md:hidden" : "lg:hidden"}${drawerShown ? "" : " drawer-closing"}`}
                onClick={closeDrawers}
              />
            )}
            {sessionsDrawer.mounted &&
              sessionsPanel(
                `drawer drawer-left flex md:hidden${sessionsDrawer.closing ? " drawer-closing" : ""}`,
                SESSIONS_DRAWER,
              )}
            {telemetryDrawer.mounted &&
              telemetry(
                `drawer drawer-right flex lg:hidden${telemetryDrawer.closing ? " drawer-closing" : ""}`,
                TELEMETRY_DRAWER,
              )}
          </div>
          {palette.mounted && (
            <CommandPalette
              commands={paletteCommands()}
              onClose={() => setPaletteOpen(false)}
              closing={palette.closing}
              onClosed={palette.done}
            />
          )}
          <BootSequence />
          <p role="status" className="sr-only">
            {announcement}
          </p>
        </div>
      </Announce.Provider>
    </AssistantName.Provider>
  );
}

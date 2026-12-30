import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type FormEvent,
  type ReactNode,
} from "react";
import {
  featureMediaUrl,
  type FeatureAction,
  type FeatureField,
  type FeatureFieldInput,
  type FeatureQuestion,
  type FeatureView,
} from "../capture/port";
import type { Outcome } from "./outcome";
import { ConfirmDialog } from "./ConfirmDialog";
import { Icon } from "./Icon";
import { LoadingRows } from "./LoadingRows";
import { useMediaQuery } from "./motion";
import { Markdown } from "./Markdown";
import { ScheduledTasks } from "./ScheduledTasks";
import { SegmentedTabs, tabId } from "./SegmentedTabs";
import { SCHEDULED_TASKS } from "./scheduled";
import {
  GROUPS,
  applies,
  cannotSwitchOn,
  editable,
  inputs,
  installed,
  invalid,
  needsConfirmation,
  refusedKey,
  sections,
  shown,
  shownValue,
  shownValues,
  stateTone,
  stateWord,
  statusLine,
  type Draft,
} from "./features";

export type FeatureOutcome = Outcome<FeatureView> & { question?: FeatureQuestion };

export type FeatureListOutcome = Outcome<FeatureView[]>;

/** What the Features page asks of the backend (ADR 0069). The model has none of these controls. */
export interface FeatureActions {
  onList: () => Promise<FeatureListOutcome>;
  onSwitch: (
    id: string,
    on: boolean,
    confirmed: boolean,
  ) => Promise<FeatureOutcome>;
  onSave: (id: string, values: FeatureFieldInput[]) => Promise<FeatureOutcome>;
  /** The secret is sent once and never comes back. */
  onSetSecret: (
    id: string,
    key: string,
    value: string,
  ) => Promise<FeatureOutcome>;
  onRemoveSecret: (id: string, key: string) => Promise<FeatureOutcome>;
  onAction: (
    id: string,
    action: string,
    argument?: string,
  ) => Promise<FeatureOutcome>;
}

/** How often the page reads the Features again: soon while one changes on its own, such as during an install. */
const BUSY_POLL_MS = 2000;
const IDLE_POLL_MS = 10000;

type Tab = "installed" | "available";
type Sub = "overview" | "settings" | "privacy";

type Dialog =
  | { kind: "switch"; view: FeatureView }
  | { kind: "action"; view: FeatureView; action: FeatureAction }
  | {
      kind: "question";
      view: FeatureView;
      question: FeatureQuestion;
      values: FeatureFieldInput[];
    };

/**
 * The Features page (ADR 0069): the optional parts of the assistant, installed, set up and switched on here. A list of
 * the Features of one tab beside the detail of the one selected, with its Overview, Settings and Privacy. The client
 * knows no Feature: each describes its fields and actions, and the page renders them.
 */
export function FeaturesView({
  actions,
  initial,
  openId,
  mediaUrl = featureMediaUrl,
  sections = {},
}: {
  actions: FeatureActions;
  initial?: FeatureView[];
  /** The Feature to show first, such as Gmail when the Mail tab sends the user here to turn it on. */
  openId?: string;
  mediaUrl?: (id: string, name: string) => string;
  /** A part of a Feature's Settings the client draws itself, by Feature id, such as the Calendar's addresses. */
  sections?: Partial<Record<string, ReactNode>>;
}) {
  const { onList, onSwitch, onSave, onSetSecret, onRemoveSecret, onAction } =
    actions;
  const [views, setViews] = useState<FeatureView[] | undefined>(initial);
  const [loadError, setLoadError] = useState<string | undefined>(undefined);
  const [tab, setTab] = useState<Tab | undefined>(undefined);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<string | undefined>(openId);
  // On a phone the list and the detail are two screens: the detail shows once a row is picked.
  const phone = useMediaQuery("(max-width: 640px)");
  const [picked, setPicked] = useState(openId !== undefined);
  const listRef = useRef<HTMLElement>(null);
  const [sub, setSub] = useState<Sub>("overview");
  const [dialog, setDialog] = useState<Dialog | undefined>(undefined);
  const [problem, setProblem] = useState<
    { id: string; text: string; key?: string } | undefined
  >(undefined);
  const [busy, setBusy] = useState(false);
  const searchId = useId();

  const read = useCallback(async () => {
    const outcome = await onList();
    if (outcome.ok) {
      setViews(outcome.value);
      setLoadError(undefined);
    } else setLoadError(outcome.problem);
  }, [onList]);

  useEffect(() => {
    if (!initial) void read();
  }, [initial, read]);

  // An install or a Sync changes a Feature on its own: read the list again, soon while one does.
  const changing = views?.some((view) => view.busy) ?? false;
  useEffect(() => {
    if (!views) return;
    const timer = setTimeout(
      () => void read(),
      changing ? BUSY_POLL_MS : IDLE_POLL_MS,
    );
    return () => clearTimeout(timer);
  }, [views, changing, read]);

  const opened = openId ? views?.find((view) => view.id === openId) : undefined;
  const currentTab: Tab =
    tab ??
    (opened ? (installed(opened) ? "installed" : "available") : undefined) ??
    (views && views.length > 0 && !views.some(installed)
      ? "available"
      : "installed");
  const listed = useMemo(
    () => shown(views ?? [], currentTab, query),
    [views, currentTab, query],
  );
  const detail = views?.find((view) => view.id === selected) ?? listed[0];

  function landed(outcome: FeatureOutcome, view: FeatureView): boolean {
    if (outcome.ok) {
      setViews((current) =>
        current?.map((each) =>
          each.id === outcome.value.id ? outcome.value : each,
        ),
      );
      setProblem(undefined);
      // The Feature acted on stays in view; one that just got installed or set up is shown where it now is.
      setSelected(outcome.value.id);
      if (!installed(view) && installed(outcome.value)) setTab("installed");
      return true;
    }
    if (outcome.code === "confirm-needed") setDialog({ kind: "switch", view });
    else
      setProblem({
        id: view.id,
        text: outcome.problem,
        key: refusedKey(outcome.problem, view),
      });
    return false;
  }

  async function run(
    view: FeatureView,
    work: () => Promise<FeatureOutcome>,
  ): Promise<FeatureOutcome> {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    landed(outcome, view);
    return outcome;
  }

  /** A call whose outcome its caller shows where it was asked, such as on a task's card: the page shows none. */
  async function inPlace(
    work: () => Promise<FeatureOutcome>,
  ): Promise<FeatureOutcome> {
    const outcome = await work();
    if (outcome.ok)
      setViews((current) =>
        current?.map((each) =>
          each.id === outcome.value.id ? outcome.value : each,
        ),
      );
    return outcome;
  }

  function toggle(view: FeatureView, on: boolean) {
    if (on && needsConfirmation(view)) setDialog({ kind: "switch", view });
    else void run(view, () => onSwitch(view.id, on, false));
  }

  function act(view: FeatureView, action: FeatureAction) {
    if (action.confirm) setDialog({ kind: "action", view, action });
    else void run(view, () => onAction(view.id, action.id, action.argument));
  }

  async function save(
    view: FeatureView,
    values: FeatureFieldInput[],
  ): Promise<boolean> {
    const outcome = await run(view, () => onSave(view.id, values));
    if (!outcome.ok && outcome.question) {
      setProblem(undefined);
      setDialog({ kind: "question", view, question: outcome.question, values });
    }
    return outcome.ok;
  }

  function choose(view: FeatureView) {
    setSelected(view.id);
    setProblem(undefined);
    setPicked(true);
  }

  function backToList() {
    setPicked(false);
    // The row the user came from takes the focus again, once the list is back.
    requestAnimationFrame(() =>
      listRef.current?.querySelector<HTMLElement>(`[data-feature="${detail?.id}"]`)?.focus(),
    );
  }

  /** The next step of a Feature that is not ready: its primary action, or its settings. */
  function nextStep(view: FeatureView) {
    choose(view);
    const primary = view.actions.find(
      (action) => action.primary && action.place === "SETTINGS",
    );
    if (primary) act(view, primary);
    else setSub("settings");
  }

  if (!views) {
    return (
      <article
        aria-labelledby="view-title-features"
        className="page page-wide text-ink"
      >
        <div className="view-head">
          <h2 id="view-title-features" className="page-heading page-heading-repeat">
            Features
          </h2>
        </div>
        {loadError ? (
          <LoadError text={loadError} onRetry={read} />
        ) : (
          <div className="features-layout">
            <LoadingRows
              label="Loading the Features."
              className="features-list gap-1"
              row={
                <div className="feature-row items-center gap-3 p-2">
                  <span className="skeleton h-5 w-5 flex-none" />
                  <span className="flex flex-1 flex-col gap-1.5">
                    <span className="skeleton h-4 w-2/5" />
                    <span className="skeleton h-3 w-1/4" />
                  </span>
                  <span className="skeleton h-6 w-11 flex-none" />
                </div>
              }
            />
            {/* The detail's shape too, so nothing moves when the list arrives. */}
            <div aria-hidden="true" className="features-detail hud-frame flex flex-col gap-3">
              <div className="flex items-start gap-4">
                <span className="skeleton h-14 w-14 flex-none" />
                <span className="flex flex-1 flex-col gap-2 pt-1">
                  <span className="skeleton h-5 w-1/3" />
                  <span className="skeleton h-3 w-4/5" />
                  <span className="skeleton h-3 w-3/5" />
                </span>
              </div>
              <span className="skeleton mt-4 h-4 w-1/2" />
              <span className="skeleton h-16 w-full" />
              <span className="skeleton h-16 w-full" />
            </div>
          </div>
        )}
      </article>
    );
  }

  const installedCount = views.filter(installed).length;
  const detailOnly = phone && picked && detail !== undefined;

  return (
    <article
      aria-labelledby="view-title-features"
      className="page page-wide text-ink"
    >
      {detailOnly && (
        <button type="button" onClick={backToList} className="header-back mb-3">
          <span aria-hidden="true">←</span>
          All Features
        </button>
      )}
      <div className={`view-head ${detailOnly ? "hidden" : ""}`}>
        <h2 id="view-title-features" className="page-heading page-heading-repeat">
          Features
        </h2>
        <SegmentedTabs
          label="Which Features"
          tabs={[
            {
              id: "installed",
              label: (
                <>
                  Installed{" "}
                  <span className="text-xs text-muted tabular-nums">
                    {installedCount}
                  </span>
                </>
              ),
            },
            {
              id: "available",
              label: (
                <>
                  Available{" "}
                  <span className="text-xs text-muted tabular-nums">
                    {views.length - installedCount}
                  </span>
                </>
              ),
            },
          ]}
          selected={currentTab}
          onSelect={setTab}
          panelId="features-tab-panel"
          idPrefix="features"
        />
        <label htmlFor={searchId} className="sr-only">
          Search Features
        </label>
        <input
          id={searchId}
          type="search"
          value={query}
          placeholder="Search features"
          onChange={(event) => setQuery(event.target.value)}
          className="hud-input w-full text-sm sm:ml-auto sm:w-64"
        />
      </div>
      {loadError && (
        <p role="alert" className="m-0 mb-2 text-sm text-danger">
          {loadError}
        </p>
      )}

      <div
        id="features-tab-panel"
        role="tabpanel"
        aria-labelledby={tabId("features", currentTab)}
        className="features-layout"
      >
        <nav
          ref={listRef}
          aria-label={
            currentTab === "installed"
              ? "Installed Features"
              : "Available Features"
          }
          className={`features-list ${detailOnly ? "hidden" : ""}`}
        >
          {GROUPS.map(({ group, label }) => {
            const inGroup = listed.filter((view) => view.group === group);
            if (inGroup.length === 0) return null;
            return (
              <section key={group} aria-label={label}>
                <h3 className="hud-label m-0 mb-2 text-accent">{label}</h3>
                <ul className="m-0 flex list-none flex-col p-0">
                  {inGroup.map((view) => (
                    <li key={view.id} className="feature-row">
                      <button
                        type="button"
                        aria-pressed={(!phone || picked) && detail?.id === view.id}
                        data-feature={view.id}
                        onClick={() => choose(view)}
                        className="feature-row-select"
                      >
                        <FeatureIcon view={view} mediaUrl={mediaUrl} />
                        <span className="min-w-0">
                          <span className="block truncate text-sm font-semibold">
                            {view.name}
                          </span>
                          <span className="block truncate text-xs text-muted">
                            {stateWord(view)}
                          </span>
                        </span>
                      </button>
                      <span className="feature-row-end gap-2">
                        {/* On a phone a row opens its own screen. */}
                        {phone && <Icon name="chevron" className="pointer-events-none h-4 w-4 -rotate-90 text-muted" />}
                        {currentTab === "installed" ? (
                          <input
                            type="checkbox"
                            role="switch"
                            aria-label={view.name}
                            checked={view.on}
                            aria-checked={view.on}
                            disabled={
                              busy || cannotSwitchOn(view) !== undefined
                            }
                            title={cannotSwitchOn(view)}
                            onChange={(event) =>
                              toggle(view, event.target.checked)
                            }
                            className="settings-switch flex-none"
                          />
                        ) : view.stage === "INSTALLING" ? (
                          <span className="hud-chip hud-chip-pending flex-none">
                            Installing
                          </span>
                        ) : (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => nextStep(view)}
                            className="hud-button hud-button-primary flex-none"
                            aria-label={`${view.stage === "NOT_SET_UP" ? "Set up" : "Install"} ${view.name}`}
                          >
                            {view.stage === "NOT_SET_UP" ? "Set up" : "Install"}
                          </button>
                        )}
                      </span>
                    </li>
                  ))}
                </ul>
              </section>
            );
          })}
          {listed.length === 0 && (
            <p className="m-0 text-sm text-muted">
              {query.trim() !== ""
                ? `No Feature matches “${query.trim()}”. Try another word, or look under ${currentTab === "installed" ? "Available" : "Installed"}.`
                : currentTab === "available"
                  ? "Everything this build ships is installed."
                  : "Nothing is installed yet. Look under Available."}
            </p>
          )}
          <p className="m-0 border-t border-line-soft pt-2 text-xs text-muted">
            Built in. Nothing is downloaded to show this list.
          </p>
        </nav>

        {detail && (!phone || picked) && (
          <FeatureDetail
            key={detail.id}
            view={detail}
            views={views}
            sub={sub}
            onSub={setSub}
            busy={busy}
            problem={problem?.id === detail.id ? problem : undefined}
            mediaUrl={mediaUrl}
            section={sections[detail.id]}
            onToggle={(on) => toggle(detail, on)}
            onConfirm={() => setDialog({ kind: "switch", view: detail })}
            onNextStep={() => nextStep(detail)}
            onAction={(action) => act(detail, action)}
            onSave={(values) => save(detail, values)}
            onSaveInPlace={(values) => inPlace(() => onSave(detail.id, values))}
            onActInPlace={(action) =>
              inPlace(() => onAction(detail.id, action.id, action.argument))
            }
            onSetSecret={(key, value) =>
              run(detail, () => onSetSecret(detail.id, key, value))
            }
            onRemoveSecret={(key) =>
              run(detail, () => onRemoveSecret(detail.id, key))
            }
          />
        )}
      </div>

      {dialog?.kind === "switch" && (
        <ConfirmDialog
          label={
            dialog.view.on
              ? `Confirm ${dialog.view.name}`
              : `Turn on ${dialog.view.name}`
          }
          onClose={() => setDialog(undefined)}
        >
          <p className="m-0">
            {dialog.view.name} reaches outside this machine. Turning it on
            allows:
          </p>
          <Reach view={dialog.view} />
          <p className="m-0 text-sm text-muted">
            Only you can answer this; the assistant cannot.
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className="hud-button hud-button-primary"
              onClick={() => {
                const view = dialog.view;
                setDialog(undefined);
                void run(view, () => onSwitch(view.id, true, true));
              }}
            >
              {dialog.view.on ? "Confirm" : "Turn on"}
            </button>
            <button
              type="button"
              className="hud-button"
              onClick={() => setDialog(undefined)}
            >
              Cancel
            </button>
          </div>
        </ConfirmDialog>
      )}
      {dialog?.kind === "action" && (
        <ConfirmDialog
          label={dialog.action.label}
          onClose={() => setDialog(undefined)}
        >
          <p className="m-0">{dialog.action.confirm}</p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className={
                dialog.action.place === "REMOVE"
                  ? "hud-button hud-button-warn"
                  : "hud-button hud-button-primary"
              }
              onClick={() => {
                const { view, action } = dialog;
                setDialog(undefined);
                void run(view, () =>
                  onAction(view.id, action.id, action.argument),
                );
              }}
            >
              {dialog.action.label}
            </button>
            <button
              type="button"
              className="hud-button"
              onClick={() => setDialog(undefined)}
            >
              Cancel
            </button>
          </div>
        </ConfirmDialog>
      )}
      {dialog?.kind === "question" && (
        <ConfirmDialog
          label={dialog.view.name}
          onClose={() => setDialog(undefined)}
        >
          <p className="m-0">{dialog.question.text}</p>
          <div className="flex flex-wrap gap-2">
            {dialog.question.options.map((option, index) => (
              <button
                key={option.value}
                type="button"
                className={
                  index === 0
                    ? "hud-button hud-button-primary"
                    : "hud-button hud-button-warn"
                }
                onClick={() => {
                  const { view, question, values } = dialog;
                  setDialog(undefined);
                  void save(view, [
                    ...values,
                    { key: question.key, value: option.value },
                  ]);
                }}
              >
                {option.label}
              </button>
            ))}
            <button
              type="button"
              className="hud-button"
              onClick={() => setDialog(undefined)}
            >
              Cancel
            </button>
          </div>
        </ConfirmDialog>
      )}
    </article>
  );
}

/** The Feature's icon, in the colour of the theme; its initials while it has none. */
/** The Feature's own icon, in the theme's accent; a Feature without one shows none (no letter monogram). */
function FeatureIcon({
  view,
  mediaUrl,
  large = false,
}: {
  view: FeatureView;
  mediaUrl: (id: string, name: string) => string;
  large?: boolean;
}) {
  if (!view.icon) return null;
  const style = {
    "--feature-icon": `url("${mediaUrl(view.id, view.icon)}")`,
  } as CSSProperties;
  return (
    <span
      aria-hidden="true"
      className={large ? "feature-icon feature-icon-large" : "feature-icon-plain"}
    >
      <span className="feature-icon-mask" style={style} />
    </span>
  );
}

/**
 * The list could not be read, said as the cold open says a lost link, in a HUD frame with danger corner marks: a danger
 * glyph in the reactor's ring style, its caption, what went wrong, and Retry, which says it is trying while it does. The glyph is not the reactor itself: the
 * backend may well be up, only this read failed.
 */
export function LoadError({ text, onRetry }: { text: string; onRetry: () => Promise<void> }) {
  const [trying, setTrying] = useState(false);
  return (
    <div role="alert" className="load-error hud-frame">
      <svg aria-hidden="true" viewBox="0 0 96 96" className="load-error-glyph">
        <circle cx="48" cy="48" r="45" className="load-error-ticks" />
        <circle cx="48" cy="48" r="36" className="load-error-ring" />
        <path d="M48 26l20 36H28z" className="load-error-mark" />
        <path d="M48 40v10M48 55v1" className="load-error-mark" />
      </svg>
      <span className="hud-label load-error-caption">Read failed</span>
      <p className="m-0 max-w-[40ch] text-center break-words">{text}</p>
      <button
        type="button"
        disabled={trying}
        onClick={async () => {
          setTrying(true);
          await onRetry();
          setTrying(false);
        }}
        className="hud-button"
      >
        {trying ? "Trying again…" : "Retry"}
      </button>
    </div>
  );
}

function Reach({ view }: { view: FeatureView }) {
  return (
    <dl className="settings-list m-0">
      {view.reach.map((reach) => (
        <div key={reach.kind} className="settings-list-row">
          <dt className="hud-label">{reach.kind}</dt>
          <dd className="m-0 text-sm">{reach.text}</dd>
        </div>
      ))}
    </dl>
  );
}

function FeatureDetail({
  view,
  views,
  sub,
  onSub,
  busy,
  problem,
  mediaUrl,
  section,
  onToggle,
  onConfirm,
  onNextStep,
  onAction,
  onSave,
  onSaveInPlace,
  onActInPlace,
  onSetSecret,
  onRemoveSecret,
}: {
  view: FeatureView;
  views: FeatureView[];
  sub: Sub;
  onSub: (sub: Sub) => void;
  busy: boolean;
  problem?: { text: string; key?: string };
  mediaUrl: (id: string, name: string) => string;
  section?: ReactNode;
  onToggle: (on: boolean) => void;
  onConfirm: () => void;
  onNextStep: () => void;
  onAction: (action: FeatureAction) => void;
  onSave: (values: FeatureFieldInput[]) => Promise<boolean>;
  onSaveInPlace: (values: FeatureFieldInput[]) => Promise<FeatureOutcome>;
  onActInPlace: (action: FeatureAction) => Promise<FeatureOutcome>;
  onSetSecret: (key: string, value: string) => Promise<FeatureOutcome>;
  onRemoveSecret: (key: string) => Promise<FeatureOutcome>;
}) {
  const tone = stateTone(view);
  const ready = view.stage === "READY";
  const primary = view.actions.find(
    (action) => action.primary && action.place === "SETTINGS",
  );
  const blocked = cannotSwitchOn(view);
  const required = view.requires.map(
    (id) => views.find((other) => other.id === id)?.name ?? id,
  );
  const status = statusLine(view);

  return (
    <section aria-label={view.name} className="features-detail hud-frame">
      <div className="flex flex-wrap items-start gap-4">
        <FeatureIcon view={view} mediaUrl={mediaUrl} large />
        <div className="min-w-0 flex-1">
          <h2 className="page-heading m-0 text-xl normal-case tracking-normal">{view.name}</h2>
          <p className="m-0 mt-1 text-sm">{view.summary}</p>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            {/* A plain On or Off is said by the switch and the Enable button already. */}
            {!["On", "Off"].includes(stateWord(view)) && (
              <span
                className={`hud-chip ${tone === "on" ? "text-accent" : tone === "warn" ? "hud-chip-warn" : ""}`}
              >
                {stateWord(view)}
              </span>
            )}
            <span className={`hud-chip ${view.crosses ? "hud-chip-warn" : ""}`}>
              {view.crosses ? "Sends data off this machine" : "Local only"}
            </span>
            {/* As on the settings page: only a change that waits for a restart is marked. */}
            {view.appliesAtRestart && <span className="hud-chip hud-chip-warn">Restart</span>}
          </div>
          {status && (
            <p role="status" className={`m-0 mt-2 text-xs ${view.busy ? "text-pending" : "text-muted"}`}>
              {status}
            </p>
          )}
        </div>
        <div className="feature-enable flex-none">
          {ready ? (
            <button
              type="button"
              disabled={busy || blocked !== undefined}
              title={blocked}
              onClick={() => onToggle(!view.on)}
              className="hud-button"
            >
              {view.on ? "Disable" : "Enable"}
            </button>
          ) : view.stage === "INSTALLING" ? null : (
            <button
              type="button"
              disabled={busy || (primary !== undefined && !primary.enabled)}
              onClick={onNextStep}
              className="hud-button hud-button-primary"
            >
              {primary?.label ?? "Set up"}
            </button>
          )}
        </div>
      </div>

      {view.waitingFor.length > 0 && (
        <p className="m-0 mt-2 text-sm text-muted">
          Requires {view.waitingFor.join(", ")}, which{" "}
          {view.waitingFor.length === 1 ? "is" : "are"} off. Its switch stays as
          you set it, and it starts again when{" "}
          {view.waitingFor.length === 1 ? "that is" : "those are"} on.
        </p>
      )}
      {view.on && needsConfirmation(view) && (
        <div role="alert" className="mt-2 text-sm text-warn">
          <p className="m-0">
            {view.problem ??
              `${view.name} reaches further than when you turned it on.`}
          </p>
          <button
            type="button"
            disabled={busy}
            onClick={onConfirm}
            className="hud-button mt-1"
          >
            Confirm what {view.name} reaches
          </button>
        </div>
      )}
      {view.problem && !(view.on && needsConfirmation(view)) && (
        <p role="alert" className="m-0 mt-2 text-sm break-words text-warn">
          {view.problem}
        </p>
      )}
      {problem && problem.key === undefined && (
        <p role="alert" className="m-0 mt-2 text-sm break-words text-danger">
          {problem.text}
        </p>
      )}

      <SegmentedTabs
        label={`${view.name} details`}
        tabs={[
          { id: "overview", label: "Overview" },
          { id: "settings", label: "Settings" },
          { id: "privacy", label: "Privacy" },
        ]}
        selected={sub}
        onSelect={onSub}
        panelId="feature-detail-panel"
        idPrefix="feature-detail"
        variant="underline"
        className="mt-4 mb-3"
      />

      <div id="feature-detail-panel" role="tabpanel" aria-labelledby={tabId("feature-detail", sub)}>

        {sub === "overview" && (
          <div className="flex flex-col gap-4">
            {view.screenshots.length > 0 && (
              <div className="feature-shots">
                {view.screenshots.map((shot) => (
                  <figure key={shot.name} className="m-0">
                    <img
                      src={mediaUrl(view.id, shot.name)}
                      alt={shot.caption}
                      className="w-full border border-line-soft"
                    />
                    <figcaption className="mt-1 text-xs text-muted">
                      {shot.caption}
                    </figcaption>
                  </figure>
                ))}
              </div>
            )}
            <div className="prose-hud text-sm leading-relaxed break-words">
              <Markdown text={view.overview} />
            </div>
            <div>
              <h3 className="hud-label m-0 mb-2 text-accent">Where it shows up</h3>
              <ul className="hud-list m-0 space-y-1 pl-5 text-sm">
                {view.surfaces.map((surface) => (
                  <li key={surface}>{surface}</li>
                ))}
              </ul>
            </div>
            <div>
              <h3 className="hud-label m-0 mb-2 text-accent">Requires</h3>
              <p className="m-0 text-sm">
                {required.length > 0
                  ? `${required.join(", ")} on.`
                  : "Nothing else."}
              </p>
            </div>
          </div>
        )}

        {sub === "settings" && (
          <div className="flex flex-col gap-6">
            {view.id === SCHEDULED_TASKS ? (
              <ScheduledTasks
                view={view}
                disabled={busy}
                onSave={onSaveInPlace}
                onAction={onActInPlace}
              />
            ) : (
              !(section && view.fields.length === 0 && view.actions.every((action) => action.place !== "SETTINGS")) &&
              sections(view).map((heading) => (
                <FeatureSettings
                  key={heading ?? ""}
                  heading={heading}
                  view={view}
                  busy={busy}
                  problem={problem}
                  onAction={onAction}
                  onSave={onSave}
                  onSetSecret={onSetSecret}
                  onRemoveSecret={onRemoveSecret}
                />
              ))
            )}
            {section}
          </div>
        )}

        {sub === "privacy" && (
          <div className="flex flex-col gap-4">
            <div>
              <h3 className="hud-label m-0 mb-2 text-accent">What it reaches</h3>
              <Reach view={view} />
            </div>
            <div>
              <h3 className="hud-label m-0 mb-2 text-accent">Disclosures</h3>
              <p className="m-0 text-sm text-muted">
                {view.crosses
                  ? "What it sends is recorded as a Disclosure. Privacy lists every Disclosure, of this Feature and the others."
                  : "None. Nothing it does leaves this machine."}
              </p>
            </div>
            {view.actions.some((action) => action.place === "REMOVE") && (
              <section aria-label={`Remove ${view.name}`} className="danger-zone">
                <h3 className="hud-label m-0 mb-2 text-danger">Remove</h3>
                <ul className="m-0 flex list-none flex-col gap-3 p-0">
                  {view.actions
                    .filter((action) => action.place === "REMOVE")
                    .map((action) => (
                      <li
                        key={`${action.id}-${action.argument ?? ""}`}
                        className="flex flex-wrap items-center gap-2"
                      >
                        <span className="min-w-0 flex-1 text-sm">
                          {action.note}
                        </span>
                        <button
                          type="button"
                          disabled={busy || !action.enabled}
                          onClick={() => onAction(action)}
                          className="hud-button hud-button-warn"
                        >
                          {action.label}
                        </button>
                      </li>
                    ))}
                </ul>
              </section>
            )}
          </div>
        )}
      </div>
    </section>
  );
}

function FeatureSettings({
  heading,
  view,
  busy,
  problem,
  onAction,
  onSave,
  onSetSecret,
  onRemoveSecret,
}: {
  heading?: string;
  view: FeatureView;
  busy: boolean;
  problem?: { text: string; key?: string };
  onAction: (action: FeatureAction) => void;
  onSave: (values: FeatureFieldInput[]) => Promise<boolean>;
  onSetSecret: (key: string, value: string) => Promise<FeatureOutcome>;
  onRemoveSecret: (key: string) => Promise<FeatureOutcome>;
}) {
  const [draft, setDraft] = useState<Draft>({});
  const [saved, setSaved] = useState(false);
  const own = view.fields.filter((field) => field.section === heading);
  const fields = own.filter((field) => applies(field, own, draft));
  const changes = inputs(fields, draft);
  const anyInvalid = fields.some(
    (field) => invalid(field, draft) !== undefined,
  );
  const savable = fields.some(editable);
  const settingsActions = view.actions.filter(
    (action) => action.place === "SETTINGS" && action.section === heading,
  );

  function edit(key: string, value: string | string[]) {
    setDraft((current) => ({ ...current, [key]: value }));
    setSaved(false);
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (busy || changes.length === 0 || anyInvalid) return;
    if (await onSave(changes)) {
      setDraft({});
      setSaved(true);
    }
  }

  if (fields.length === 0 && settingsActions.length === 0) {
    return <p className="m-0 text-sm text-muted">Nothing to set.</p>;
  }

  const form = (
    <form
      onSubmit={(event) => void submit(event)}
      aria-label={heading === undefined ? `${view.name} settings` : undefined}
      noValidate
    >
      {fields.map((field) => (
        <FieldRow
          key={field.key}
          field={field}
          draft={draft}
          busy={busy}
          refused={
            problem?.key === field.key
              ? problem.text.slice(field.key.length + 2)
              : undefined
          }
          onEdit={edit}
          onSetSecret={onSetSecret}
          onRemoveSecret={onRemoveSecret}
        />
      ))}
      {settingsActions.length > 0 && (
        <ul className="m-0 mt-3 flex list-none flex-wrap gap-2 p-0">
          {settingsActions.map((action) => (
            <li
              key={`${action.id}-${action.argument ?? ""}`}
              className="flex flex-wrap items-center gap-2"
            >
              <button
                type="button"
                disabled={busy || !action.enabled}
                onClick={() => onAction(action)}
                className={
                  action.primary
                    ? "hud-button hud-button-primary"
                    : "hud-button"
                }
              >
                {action.label}
              </button>
              {action.note && (
                <span className="text-xs text-muted">{action.note}</span>
              )}
            </li>
          ))}
        </ul>
      )}
      {savable && (
        <div
          className={`settings-actions feature-save mt-3 ${changes.length > 0 ? "feature-save-dirty" : ""}`}
        >
          {changes.length > 0 && (
            <span className="mr-auto text-sm text-warn">Unsaved changes</span>
          )}
          <button
            type="submit"
            disabled={busy || changes.length === 0 || anyInvalid}
            className="hud-button hud-button-primary"
          >
            Save
          </button>
          {changes.length > 0 && (
            <button
              type="button"
              onClick={() => setDraft({})}
              className="hud-button"
            >
              Discard changes
            </button>
          )}
          <span role="status" className="saved-note text-xs">
            {saved ? "Saved." : ""}
          </span>
        </div>
      )}
    </form>
  );
  return heading === undefined ? (
    form
  ) : (
    <section aria-label={heading}>
      <h3 className="hud-label m-0 text-accent">{heading}</h3>
      {form}
    </section>
  );
}

/** The backend's units as a reader takes them: a bare "h" is a clock hour. */
const unitText = (unit: string): string => (unit === "h" ? "hour, 0–23" : unit);

export function FieldRow({
  field,
  draft,
  busy,
  refused,
  onEdit,
  onSetSecret,
  onRemoveSecret,
}: {
  field: FeatureField;
  draft: Draft;
  busy: boolean;
  refused?: string;
  onEdit: (key: string, value: string | string[]) => void;
  onSetSecret?: (key: string, value: string) => Promise<FeatureOutcome>;
  onRemoveSecret?: (key: string) => Promise<FeatureOutcome>;
}) {
  const id = useId();
  const notesId = `${id}-notes`;
  const [secret, setSecret] = useState("");
  const locked = field.locked !== undefined;
  const problem = refused ?? invalid(field, draft);
  const described = problem ? notesId : undefined;
  const value = shownValue(field, draft);
  const values = shownValues(field, draft);

  const group = field.kind === "CHOICE" || field.kind === "MULTI";
  const label =
    group || field.kind === "PROSE" || field.kind === "LINK" ? (
      <span className="text-ink">{field.label}</span>
    ) : (
      <label htmlFor={id} className="text-ink">
        {field.label}
      </label>
    );

  let control;
  switch (field.kind) {
    case "SWITCH":
      control = (
        <input
          id={id}
          type="checkbox"
          role="switch"
          checked={value === "true"}
          aria-checked={value === "true"}
          disabled={busy || locked}
          onChange={(event) => onEdit(field.key, String(event.target.checked))}
          className="settings-switch"
        />
      );
      break;
    case "NUMBER":
      control = (
        <span className="flex items-baseline gap-2">
          <input
            id={id}
            type="number"
            min={field.min}
            max={field.max}
            value={value}
            disabled={busy || locked}
            aria-invalid={problem ? true : undefined}
            aria-describedby={described}
            onChange={(event) => onEdit(field.key, event.target.value)}
            className="hud-input w-24 font-mono text-sm"
          />
          {field.unit && (
            <span className="settings-unit shrink-0 font-mono text-xs text-muted">{unitText(field.unit)}</span>
          )}
        </span>
      );
      break;
    case "TEXT":
    case "PATH":
    case "PASSWORD":
      control = (
        <input
          id={id}
          type={field.kind === "PASSWORD" ? "password" : "text"}
          autoComplete={field.kind === "PASSWORD" ? "new-password" : undefined}
          value={value}
          disabled={busy || locked}
          aria-invalid={problem ? true : undefined}
          aria-describedby={described}
          onChange={(event) => onEdit(field.key, event.target.value)}
          className="hud-input w-full text-sm"
        />
      );
      break;
    case "LONG_TEXT":
      control = (
        <textarea
          id={id}
          rows={4}
          value={value}
          disabled={busy || locked}
          aria-invalid={problem ? true : undefined}
          aria-describedby={described}
          onChange={(event) => onEdit(field.key, event.target.value)}
          className="hud-input w-full resize-y text-sm leading-relaxed [field-sizing:content]"
        />
      );
      break;
    case "PROSE":
      control = (
        <p className="m-0 text-sm leading-relaxed break-words whitespace-pre-line">
          {field.value}
        </p>
      );
      break;
    case "LINK":
      control = (
        <a
          id={id}
          href={field.value}
          target="_blank"
          rel="noopener noreferrer"
          aria-describedby={described}
          className="hud-button hud-button-primary"
        >
          {field.label}
        </a>
      );
      break;
    case "FIXED":
      control = (
        <output id={id} className="font-mono text-sm break-all">
          {field.value}
        </output>
      );
      break;
    case "SECRET":
      control = (
        <span className="flex flex-wrap items-center justify-end gap-2">
          <span
            className={`hud-chip ${field.secretSource ? "text-accent" : "hud-chip-warn"}`}
          >
            {field.secretSource === "ENVIRONMENT"
              ? "Set by environment"
              : field.secretSource === "STORED"
                ? "Stored"
                : "Not set"}
          </span>
          {!locked && field.secretSource !== "ENVIRONMENT" && (
            <>
              <input
                id={id}
                type="password"
                autoComplete="new-password"
                value={secret}
                onChange={(event) => setSecret(event.target.value)}
                className="hud-input w-56 max-w-full text-sm"
              />
              <button
                type="button"
                disabled={busy || secret.trim() === ""}
                onClick={() => {
                  const entered = secret.trim();
                  // The field is emptied at once: the value is not kept in the page.
                  setSecret("");
                  void onSetSecret?.(field.key, entered);
                }}
                className="hud-button hud-button-primary"
              >
                {field.secretSource ? "Replace" : "Store"}
              </button>
              {field.secretSource === "STORED" && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void onRemoveSecret?.(field.key)}
                  className="hud-button hud-button-warn"
                >
                  Remove
                </button>
              )}
            </>
          )}
        </span>
      );
      break;
    case "CHOICE":
      control = (
        <div
          role="radiogroup"
          aria-label={field.label}
          className="flex w-full flex-col"
        >
          {field.options.map((option) => (
            <button
              key={option.value}
              type="button"
              role="radio"
              aria-checked={value === option.value}
              aria-pressed={value === option.value}
              disabled={busy || locked}
              onClick={() => onEdit(field.key, option.value)}
              className="hud-option text-left"
            >
              <span aria-hidden="true" className="option-pip" />
              <span className="min-w-0">
                <span className="block">
                  {option.label}{" "}
                  {option.meta && (
                    <span className="font-mono text-xs text-muted">
                      {option.meta}
                    </span>
                  )}
                </span>
                {option.note && (
                  <span className="block text-xs text-muted">
                    {option.note}
                  </span>
                )}
              </span>
            </button>
          ))}
        </div>
      );
      break;
    case "MULTI":
      control = (
        <ul
          aria-label={field.label}
          className="m-0 flex w-full list-none flex-col gap-1 p-0"
        >
          {field.options.map((option) => (
            <li key={option.value}>
              <label className="flex items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={values.includes(option.value)}
                  disabled={busy || locked}
                  onChange={(event) =>
                    onEdit(
                      field.key,
                      event.target.checked
                        ? [...values, option.value]
                        : values.filter((other) => other !== option.value),
                    )
                  }
                />
                {option.label}
                {option.meta && (
                  <span className="font-mono text-xs text-muted">
                    {option.meta}
                  </span>
                )}
              </label>
            </li>
          ))}
        </ul>
      );
      break;
  }

  const wide = group || field.kind === "LONG_TEXT" || field.kind === "PROSE";
  return (
    <div
      className={wide ? "py-2" : "settings-row"}
      role={group ? "group" : undefined}
      aria-label={group ? field.label : undefined}
    >
      <div className={wide ? "mb-1" : "settings-label"}>{label}</div>
      <div className={wide ? "" : "settings-control"}>{control}</div>
      <div
        id={notesId}
        className={
          wide ? "mt-1 text-xs text-muted" : "settings-notes text-xs text-muted"
        }
      >
        {problem && (
          <span role="alert" className="field-error">
            <Icon name="warning" className="h-3.5 w-3.5" />
            {problem}
          </span>
        )}
        {field.locked && <span className="block">{field.locked}</span>}
        {field.note && <span className="block">{field.note}</span>}
      </div>
    </div>
  );
}

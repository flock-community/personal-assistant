import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode, type Ref } from "react";
import type { FeatureAction, FeatureField, FeatureFieldInput, FeatureView } from "../capture/port";
import { ConfirmDialog } from "./ConfirmDialog";
import { FieldRow, type FeatureOutcome } from "./FeaturesView";
import { Icon } from "./Icon";
import { inputs, invalid, refusedKey, type Draft } from "./features";
import { motionToken, prefersReducedMotion } from "./motion";
import { added, newTaskInputs, scheduledTasks, shownFor, type ScheduledTask, type TriggerKind } from "./scheduled";

const TRIGGER_ICONS: Record<TriggerKind, "clock" | "repeat" | "mail" | "spark"> = {
  time: "clock",
  interval: "repeat",
  mail: "mail",
  developments: "spark",
};

/** Said once, as the tooltip of every Run now, rather than as a line under each task. */
const RUN_TIP = "Run now: at once, also outside its time or in the quiet hours. It still gives way to a reply.";

/** The parts of a task's line, each kept on one line, so "next Mon 14 Dec 07:30" never breaks inside. */
function MetaText({ parts }: { parts: string[] }) {
  return (
    <span className="task-meta-text">
      {parts.map((part, index) => (
        <span key={part}>
          {index > 0 && " · "}
          <span className="whitespace-nowrap">{part}</span>
        </span>
      ))}
    </span>
  );
}

type Save = (values: FeatureFieldInput[]) => Promise<FeatureOutcome>;
type Act = (action: FeatureAction) => Promise<FeatureOutcome>;

/** What came of a Run now, said on the card it was asked on. */
type Result = { tone: "ok" | "quiet" | "danger"; text: string };

/** A refusal of a field: its key and why, without the key the backend puts in front. */
type Refusal = { key?: string; text: string };

function refusal(outcome: FeatureOutcome & { ok: false }, view: FeatureView): Refusal {
  const key = refusedKey(outcome.problem, view);
  return { key, text: key ? outcome.problem.slice(key.length + 2) : outcome.problem };
}

/** A run that failed is red; one that ran without a message, or did not start, is said plainly. */
function ranTone(code: string | undefined): Result["tone"] {
  return code === "task-failed" || code === "task-expired" ? "danger" : "quiet";
}

/**
 * The Settings of Scheduled tasks (ADR 0079): the user's tasks as a list of cards, each with its own switch, Run now,
 * Edit and Delete; a card for a new one; the built-in tasks; and the quiet hours, each part saved on its own. It is
 * drawn from the fields and actions the backend gives for the Feature.
 */
export function ScheduledTasks({
  view,
  disabled,
  onSave,
  onAction,
}: {
  view: FeatureView;
  disabled: boolean;
  onSave: Save;
  onAction: Act;
}) {
  const model = scheduledTasks(view);
  const own = model.tasks.filter((task) => !task.builtIn);
  const builtIn = model.tasks.filter((task) => task.builtIn);
  const [creating, setCreating] = useState(false);
  const [fresh, setFresh] = useState<string[]>([]);
  const [deleting, setDeleting] = useState<ScheduledTask | undefined>(undefined);
  const [removing, setRemoving] = useState<string | undefined>(undefined);
  const [removeProblem, setRemoveProblem] = useState<{ id: string; text: string } | undefined>(undefined);
  const newButton = useRef<HTMLButtonElement>(null);
  const headingId = useId();

  async function create(values: FeatureFieldInput[]): Promise<FeatureOutcome> {
    const outcome = await onSave(values);
    if (outcome.ok) {
      setFresh(added(view, outcome.value));
      setCreating(false);
      requestAnimationFrame(() => newButton.current?.focus());
    }
    return outcome;
  }

  async function remove(task: ScheduledTask) {
    if (!task.remove) return;
    setDeleting(undefined);
    setRemoving(task.id);
    setRemoveProblem(undefined);
    const outcome = await onAction(task.remove);
    setRemoving(undefined);
    if (outcome.ok) requestAnimationFrame(() => newButton.current?.focus());
    else setRemoveProblem({ id: task.id, text: outcome.problem });
  }

  const card = (task: ScheduledTask) => (
    <TaskCard
      key={task.id}
      task={task}
      view={view}
      disabled={disabled || removing === task.id}
      fresh={fresh.includes(task.id)}
      problem={removeProblem?.id === task.id ? removeProblem.text : undefined}
      onSave={onSave}
      onAction={onAction}
      onDelete={() => setDeleting(task)}
    />
  );

  return (
    <div className="tasks-page">
      <section aria-labelledby={headingId} className="tasks-section">
        <div className="tasks-head">
          <h3 id={headingId} className="hud-label m-0 text-accent">
            Your tasks <span className="tasks-count">({own.length})</span>
          </h3>
          {!creating && own.length > 0 && (
            <button
              ref={newButton}
              type="button"
              disabled={disabled}
              onClick={() => setCreating(true)}
              className="hud-button hud-button-primary tasks-new"
            >
              <Icon name="plus" />
              New task
            </button>
          )}
        </div>
        <Collapsible open={creating}>
          {creating && (
            <NewTaskCard
              view={view}
              form={model.form}
              disabled={disabled}
              onCreate={create}
              onCancel={() => {
                setCreating(false);
                requestAnimationFrame(() => newButton.current?.focus());
              }}
            />
          )}
        </Collapsible>
        {own.length > 0 ? (
          <ul className="tasks-list">{own.map(card)}</ul>
        ) : (
          !creating && (
            <div className="tasks-empty">
              <span className="tasks-empty-icon" aria-hidden="true">
                <Icon name="clock" className="h-5 w-5" />
              </span>
              <p className="m-0 text-sm">
                No tasks of your own yet. Say what the assistant should do, and when, such as a reminder every Friday.
              </p>
              <button
                ref={newButton}
                type="button"
                disabled={disabled}
                onClick={() => setCreating(true)}
                className="hud-button hud-button-primary"
              >
                <Icon name="plus" />
                New task
              </button>
            </div>
          )
        )}
      </section>

      <section aria-label="Built in" className="tasks-section">
        <h3 className="hud-label m-0 text-accent">
          Built in <span className="tasks-count">({builtIn.length + 1})</span>
        </h3>
        <ul className="tasks-list">
          <RoundCard view={view} model={model.round} disabled={disabled} onSave={onSave} onAction={onAction} />
          {builtIn.map(card)}
        </ul>
      </section>

      {model.quiet.fields.length > 0 && (
        <section aria-label={model.quiet.title} className="tasks-section">
          <h3 className="hud-label m-0 text-accent">{model.quiet.title}</h3>
          <FieldsForm view={view} fields={model.quiet.fields} label={model.quiet.title} disabled={disabled} onSave={onSave} />
        </section>
      )}

      {deleting && (
        <DeleteTaskDialog task={deleting} onDelete={() => void remove(deleting)} onCancel={() => setDeleting(undefined)} />
      )}
    </div>
  );
}

/** Its children stay in the page while it closes, so it can fold away; a closed one cannot be reached. */
function Collapsible({ open, children }: { open: boolean; children: ReactNode }) {
  return (
    <div className="collapsible" data-open={open || undefined} inert={!open}>
      <div className="collapsible-inner">{children}</div>
    </div>
  );
}

function DeleteTaskDialog({
  task,
  onDelete,
  onCancel,
}: {
  task: ScheduledTask;
  onDelete: () => void;
  onCancel: () => void;
}) {
  const cancel = useRef<HTMLButtonElement>(null);
  const [closing, setClosing] = useState(false);
  // The dialog focuses its first button as it opens; the safe answer takes the focus after it.
  useEffect(() => cancel.current?.focus(), []);
  function leave(then: () => void) {
    setClosing(true);
    setTimeout(then, prefersReducedMotion() ? 0 : motionToken("--dur-exit"));
  }
  return (
    <ConfirmDialog label="Delete this task?" onClose={onCancel} closing={closing}>
      <p className="m-0 line-clamp-3 font-semibold break-words">{task.title}</p>
      <p className="m-0 text-sm text-muted">Its runs are deleted. The conversations it wrote stay.</p>
      <div className="flex flex-wrap gap-2">
        <button type="button" className="hud-button hud-button-danger-solid" onClick={() => leave(onDelete)}>
          <Icon name="trash" />
          Delete
        </button>
        <button ref={cancel} type="button" className="hud-button" onClick={() => leave(onCancel)}>
          Cancel
        </button>
      </div>
    </ConfirmDialog>
  );
}

/** An icon button with its name for assistive tech and as a tooltip. */
function IconButton({
  icon,
  label,
  tip,
  text,
  onClick,
  disabled,
  pending = false,
  danger = false,
  expanded,
  controls,
  buttonRef,
}: {
  icon: "play" | "pencil" | "trash";
  label: string;
  tip: string;
  /** Shown beside the icon where there is room: only for the primary action. */
  text?: string;
  onClick: () => void;
  disabled: boolean;
  pending?: boolean;
  danger?: boolean;
  expanded?: boolean;
  controls?: string;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  return (
    <button
      ref={buttonRef}
      type="button"
      aria-label={label}
      title={tip}
      aria-busy={pending || undefined}
      aria-expanded={expanded}
      aria-controls={controls}
      disabled={disabled || pending}
      onClick={onClick}
      className={`hud-button hud-button-quiet task-action ${danger ? "task-action-danger" : ""} ${text ? "task-action-labelled" : ""}`}
    >
      {pending ? <span aria-hidden="true" className="indicator-ring" /> : <Icon name={icon} />}
      {text && (
        <span aria-hidden="true" className="task-action-text">
          {text}
        </span>
      )}
    </button>
  );
}

/**
 * What a run or a switch just did, said in the meta line in place of the schedule, so the card keeps its height. A live
 * region is only read out when it changes, so it is always there, empty while there is nothing to say.
 */
function RunStatus({ result }: { result?: Result }) {
  return (
    <span role="status" className={result ? `task-meta-text task-run-status task-result-${result.tone}` : undefined}>
      {result && (
        <>
          <Icon name={result.tone === "danger" ? "warning" : result.tone === "ok" ? "check" : "clock"} className="h-3 w-3" />
          {result.text}
        </>
      )}
    </span>
  );
}

/** A result that is not a failure gives the line back to the schedule after a while; a failure stays until the next try. */
function useFadingResult(): [Result | undefined, (result: Result | undefined) => void] {
  const [result, setResult] = useState<Result | undefined>(undefined);
  useEffect(() => {
    if (!result || result.tone === "danger") return;
    const timer = setTimeout(() => setResult(undefined), 8000);
    return () => clearTimeout(timer);
  }, [result]);
  return [result, setResult];
}

function TaskCard({
  task,
  view,
  disabled,
  fresh,
  problem,
  onSave,
  onAction,
  onDelete,
}: {
  task: ScheduledTask;
  view: FeatureView;
  disabled: boolean;
  fresh: boolean;
  problem?: string;
  onSave: Save;
  onAction: Act;
  onDelete: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(task.prompt);
  const [refused, setRefused] = useState<string | undefined>(undefined);
  const [saving, setSaving] = useState(false);
  const [running, setRunning] = useState(false);
  const [switching, setSwitching] = useState<boolean | undefined>(undefined);
  const [result, setResult] = useFadingResult();
  const field = useRef<HTMLTextAreaElement>(null);
  const edit = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  const editorId = useId();
  const promptId = useId();
  const errorId = useId();

  function open() {
    setDraft(task.prompt);
    setRefused(undefined);
    setEditing(true);
    requestAnimationFrame(() => field.current?.focus());
  }

  function close() {
    setEditing(false);
    setRefused(undefined);
    requestAnimationFrame(() => edit.current?.focus());
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (draft.trim() === task.prompt.trim()) return close();
    setSaving(true);
    if (!task.promptField) return close();
    const outcome = await onSave([{ key: task.promptField.key, value: draft }]);
    setSaving(false);
    if (outcome.ok) close();
    else {
      setRefused(refusal(outcome, view).text);
      field.current?.focus();
    }
  }

  async function run() {
    if (!task.run) return;
    setRunning(true);
    setResult(undefined);
    const outcome = await onAction(task.run);
    setRunning(false);
    setResult(
      outcome.ok
        ? { tone: "ok", text: "Ran. Its answer is in a new conversation." }
        : { tone: ranTone(outcome.code), text: outcome.problem },
    );
  }

  async function toggle(on: boolean) {
    setSwitching(on);
    setResult(undefined);
    const outcome = await onSave([{ key: task.switchKey, value: String(on) }]);
    setSwitching(undefined);
    if (!outcome.ok) setResult({ tone: "danger", text: outcome.problem });
  }

  const on = switching ?? task.on;
  const shown = result ?? (problem ? { tone: "danger" as const, text: problem } : undefined);
  const status: Result | undefined = running ? { tone: "quiet", text: "Running…" } : shown;

  return (
    <li className="task-item">
      <article
        aria-labelledby={titleId}
        className="hud-frame task-card"
        data-on={on || undefined}
        data-open={editing || undefined}
        data-fresh={fresh || undefined}
      >
        <div className="task-card-head">
          <span className="task-glyph" aria-hidden="true">
            <Icon name={task.builtIn ? "tasks" : TRIGGER_ICONS[task.trigger]} />
          </span>
          <div className="task-main">
            <h4 className="task-title-wrap m-0">
              <button
                id={titleId}
                type="button"
                tabIndex={-1}
                onClick={() => (editing ? close() : open())}
                className="task-title"
              >
                {task.title}
              </button>
            </h4>
            <p className="task-meta m-0">
              {task.builtIn && <span className="hud-chip">Built-in</span>}
              {task.failed && !running && (
                <span className="hud-chip task-chip-failed">
                  <Icon name="warning" className="h-3 w-3" />
                  Last run {task.lastRun}
                </span>
              )}
              {task.readsGmail && (
                <span className="hud-chip task-chip-info">
                  <Icon name="mail" className="h-3 w-3" />
                  Reads Gmail
                </span>
              )}
              {task.waitsForIdle && (
                <span className="hud-chip" title="Waits until you are idle">
                  <Icon name="idle" className="h-3 w-3" />
                  When idle
                </span>
              )}
              {!status && (
                <MetaText parts={[...task.meta, ...(task.lastRun && !task.failed ? [`last run: ${task.lastRun}`] : [])]} />
              )}
              <RunStatus result={status} />
            </p>
          </div>
          <div className="task-actions">
            {task.run && (
              <IconButton
                icon="play"
                label={`${task.run.label}: ${task.title}`}
                tip={RUN_TIP}
                text="Run now"
                pending={running}
                disabled={disabled || !task.run.enabled}
                onClick={() => void run()}
              />
            )}
            <IconButton
              icon="pencil"
              label={`Edit: ${task.title}`}
              tip="Edit"
              expanded={editing}
              controls={editorId}
              disabled={disabled}
              buttonRef={edit}
              onClick={() => (editing ? close() : open())}
            />
            {task.remove ? (
              <IconButton
                icon="trash"
                label={`${task.remove.label}: ${task.title}`}
                tip="Delete"
                danger
                disabled={disabled || !task.remove.enabled}
                onClick={onDelete}
              />
            ) : (
              <span aria-hidden="true" className="task-action-slot" />
            )}
          </div>
          <span className="task-switch">
            <input
              type="checkbox"
              role="switch"
              aria-label={task.title}
              title={`Turn ${on ? "off" : "on"}: ${task.title}`}
              checked={on}
              aria-checked={on}
              disabled={disabled || switching !== undefined}
              onChange={(event) => void toggle(event.target.checked)}
              className="settings-switch"
            />
          </span>
        </div>
        <Collapsible open={editing}>
          <form id={editorId} onSubmit={(event) => void save(event)} noValidate className="task-editor" aria-label={`Edit: ${task.title}`}>
            <label htmlFor={promptId} className="task-field-label">
              {task.promptField?.label ?? "What it does"}
            </label>
            <textarea
              ref={field}
              id={promptId}
              rows={3}
              value={draft}
              disabled={saving}
              aria-invalid={refused ? true : undefined}
              aria-describedby={refused ? errorId : undefined}
              onChange={(event) => setDraft(event.target.value)}
              className="hud-input task-textarea"
            />
            <FieldError id={errorId} text={refused} />
            <p className="task-hint m-0">When it runs stays as it is. For another time or trigger, create a new task.</p>
            <div className="task-editor-actions">
              <button type="submit" disabled={saving} className="hud-button hud-button-primary">
                Save
              </button>
              <button type="button" onClick={close} className="hud-button">
                Cancel
              </button>
            </div>
          </form>
        </Collapsible>
      </article>
    </li>
  );
}

function FieldError({ id, text }: { id: string; text?: string }) {
  return (
    <p id={id} role="alert" className="field-error m-0">
      {text && (
        <>
          <Icon name="warning" className="mt-0.5 h-3.5 w-3.5" />
          <span>{text}</span>
        </>
      )}
    </p>
  );
}

/** The built-in Round as a card: Run now, and its settings and latest brief behind Edit. */
function RoundCard({
  view,
  model,
  disabled,
  onSave,
  onAction,
}: {
  view: FeatureView;
  model: ReturnType<typeof scheduledTasks>["round"];
  disabled: boolean;
  onSave: Save;
  onAction: Act;
}) {
  const [editing, setEditing] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useFadingResult();
  const edit = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  const editorId = useId();
  const title = model.title;
  const status: Result | undefined = running ? { tone: "quiet", text: "Running…" } : result;

  async function run() {
    if (!model.run) return;
    setRunning(true);
    setResult(undefined);
    const outcome = await onAction(model.run);
    setRunning(false);
    setResult(
      outcome.ok
        ? { tone: "ok", text: "Ran. The assistant reads the new brief in your next conversation." }
        : { tone: "quiet", text: outcome.problem },
    );
  }

  function close() {
    setEditing(false);
    requestAnimationFrame(() => edit.current?.focus());
  }

  const every = [
    model.every && `every ${model.every} minutes`,
    model.idle && `once you are idle for ${model.idle} minutes`,
  ].filter(Boolean);

  return (
    <li className="task-item">
      <article aria-labelledby={titleId} className="hud-frame task-card" data-on={view.on || undefined} data-open={editing || undefined}>
        <div className="task-card-head">
          <span className="task-glyph" aria-hidden="true">
            <Icon name="reactor" />
          </span>
          <div className="task-main">
            <h4 className="task-title-wrap m-0">
              <button
                id={titleId}
                type="button"
                tabIndex={-1}
                onClick={() => (editing ? close() : setEditing(true))}
                className="task-title"
              >
                {title}
              </button>
            </h4>
            <p className="task-meta m-0">
              <span className="hud-chip">Built-in</span>
              {!status && (
                <span className="task-meta-text task-meta-line">
                  A brief of what changed{every.length > 0 ? `, ${every.join(" ")}` : ""}
                </span>
              )}
              <RunStatus result={status} />
            </p>
          </div>
          <div className="task-actions">
            {model.run && (
              <IconButton
                icon="play"
                label={model.run.label}
                tip={RUN_TIP}
                text="Run now"
                pending={running}
                disabled={disabled || !model.run.enabled}
                onClick={() => void run()}
              />
            )}
            <IconButton
              icon="pencil"
              label={`Edit: ${title}`}
              tip="Edit"
              expanded={editing}
              controls={editorId}
              disabled={disabled}
              buttonRef={edit}
              onClick={() => (editing ? close() : setEditing(true))}
            />
          </div>
          <span className="task-switch task-status-slot">
            <span
              className="hud-chip task-status"
              data-on={view.on || undefined}
              title={view.on ? `Runs while ${view.name} is on` : `Follows the ${view.name} switch`}
            >
              <span aria-hidden="true" className="task-status-dot" />
              {view.on ? "Always on" : "Off"}
            </span>
          </span>
        </div>
        <Collapsible open={editing}>
          <div id={editorId} className="task-editor">
            {model.brief && (
              <div>
                <p className="task-field-label m-0">{model.brief.label}</p>
                <p className="record m-0 mt-1 text-sm whitespace-pre-wrap">{model.brief.value}</p>
                {model.brief.note && <p className="task-hint m-0 mt-1">{model.brief.note}</p>}
              </div>
            )}
            <FieldsForm
              view={view}
              fields={model.fields}
              label={`${title} settings`}
              covers="Saves what it reads and how often it runs."
              disabled={disabled}
              onSave={onSave}
              onDone={close}
            />
          </div>
        </Collapsible>
      </article>
    </li>
  );
}

/**
 * A few settings saved on their own. With `onDone` (inside a card's editor) Save and Cancel are always there and close
 * it; without, they show once something changed.
 */
function FieldsForm({
  view,
  fields,
  label,
  covers,
  disabled,
  onSave,
  onDone,
}: {
  view: FeatureView;
  fields: FeatureField[];
  label: string;
  /** Said beside Save when one Save holds more than one kind of setting. */
  covers?: string;
  disabled: boolean;
  onSave: Save;
  onDone?: () => void;
}) {
  const [draft, setDraft] = useState<Draft>({});
  const [saving, setSaving] = useState(false);
  const [refused, setRefused] = useState<Refusal | undefined>(undefined);
  const [saved, setSaved] = useState(false);
  const changes = inputs(fields, draft);
  const anyInvalid = fields.some((field) => invalid(field, draft) !== undefined);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (anyInvalid) return;
    if (changes.length === 0) return onDone?.();
    setSaving(true);
    const outcome = await onSave(changes);
    setSaving(false);
    if (outcome.ok) {
      setDraft({});
      setRefused(undefined);
      setSaved(true);
      onDone?.();
    } else setRefused(refusal(outcome, view));
  }

  function cancel() {
    setDraft({});
    setRefused(undefined);
    onDone?.();
  }

  return (
    <form onSubmit={(event) => void submit(event)} aria-label={label} noValidate className="fields-form">
      {fields.map((field) => (
        <FieldRow
          key={field.key}
          field={field}
          draft={draft}
          busy={disabled || saving}
          refused={refused?.key === field.key ? refused.text : undefined}
          onEdit={(key, value) => {
            setDraft((current) => ({ ...current, [key]: value }));
            setSaved(false);
          }}
        />
      ))}
      {refused && refused.key === undefined && <FieldError id={`${label}-error`} text={refused.text} />}
      {(onDone || changes.length > 0 || saved) && (
        <div className="task-editor-actions">
          {(onDone || changes.length > 0) && (
            <>
              <button type="submit" disabled={disabled || saving || anyInvalid} className="hud-button hud-button-primary">
                Save
              </button>
              <button type="button" onClick={cancel} className="hud-button">
                Cancel
              </button>
              {covers && <span className="text-xs text-muted">{covers}</span>}
            </>
          )}
          <span role="status" className="saved-note text-xs">
            {saved && changes.length === 0 ? "Saved." : ""}
          </span>
        </div>
      )}
    </form>
  );
}

/** The form for a new task: the trigger picks which of At and Mail query it asks for. */
function NewTaskCard({
  view,
  form,
  disabled,
  onCreate,
  onCancel,
}: {
  view: FeatureView;
  form: FeatureField[];
  disabled: boolean;
  onCreate: Save;
  onCancel: () => void;
}) {
  const field = (key: string) => form.find((each) => each.key === `task.${key}`);
  const promptField = field("prompt");
  const triggerField = field("trigger");
  const atField = field("at");
  const queryField = field("query");
  const waitField = field("wait_for_idle");
  const scopeField = field("scope");
  const gmail = scopeField?.options[0];

  const [prompt, setPrompt] = useState("");
  const [trigger, setTrigger] = useState(triggerField?.value || "once");
  const [at, setAt] = useState("");
  const [query, setQuery] = useState("");
  const [waitForIdle, setWaitForIdle] = useState(waitField?.value !== "false");
  const [readsGmail, setReadsGmail] = useState(false);
  const [refused, setRefused] = useState<Refusal | undefined>(undefined);
  const [saving, setSaving] = useState(false);
  const ids = {
    prompt: useId(),
    trigger: useId(),
    at: useId(),
    query: useId(),
    wait: useId(),
    gmail: useId(),
    error: useId(),
  };
  const fieldOf: Record<string, string> = {
    "task.prompt": ids.prompt,
    "task.trigger": ids.trigger,
    "task.at": ids.at,
    "task.query": ids.query,
    "task.wait_for_idle": ids.wait,
    "task.scope": ids.gmail,
  };
  const promptRef = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    requestAnimationFrame(() => promptRef.current?.focus());
  }, []);

  const problemAt = (key: string) => (refused?.key === key ? refused.text : undefined);
  const invalidProps = (key: string) =>
    problemAt(key)
      ? { "aria-invalid": true as const, "aria-describedby": `${fieldOf[key]}-error` }
      : {};

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    const outcome = await onCreate(
      newTaskInputs(form, { prompt, trigger, at, query, waitForIdle, scope: readsGmail && gmail ? [gmail.value] : [] }),
    );
    setSaving(false);
    if (outcome.ok) return;
    const refusedNow = refusal(outcome, view);
    setRefused(refusedNow);
    const target = refusedNow.key ? fieldOf[refusedNow.key] : undefined;
    if (target) requestAnimationFrame(() => document.getElementById(target)?.focus());
  }

  const once = trigger === "once";

  return (
    <form onSubmit={(event) => void submit(event)} noValidate aria-label="New task" className="hud-frame task-card task-new">
      <div className="task-new-head">
        <span className="task-glyph" aria-hidden="true">
          <Icon name="plus" />
        </span>
        <h4 className="task-new-title m-0">New task</h4>
      </div>
      <div className="task-editor">
        <div className="task-field">
          <label htmlFor={ids.prompt} className="task-field-label">
            {promptField?.label ?? "What it does"}
          </label>
          <textarea
            ref={promptRef}
            id={ids.prompt}
            rows={3}
            value={prompt}
            onChange={(event) => setPrompt(event.target.value)}
            className="hud-input task-textarea"
            {...invalidProps("task.prompt")}
          />
          <FieldError id={`${ids.prompt}-error`} text={problemAt("task.prompt")} />
          {promptField?.note && <p className="task-hint m-0">{promptField.note}</p>}
        </div>

        <div className="task-field-row">
          {triggerField && (
            <div className="task-field">
              <label htmlFor={ids.trigger} className="task-field-label">
                {triggerField.label}
              </label>
              <select
                id={ids.trigger}
                value={trigger}
                onChange={(event) => setTrigger(event.target.value)}
                className="hud-input task-select"
                {...invalidProps("task.trigger")}
              >
                {triggerField.options.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
              <FieldError id={`${ids.trigger}-error`} text={problemAt("task.trigger")} />
            </div>
          )}
          {atField && shownFor(form, atField.key, trigger) && (
            <div className="task-field">
              <label htmlFor={ids.at} className="task-field-label">
                {once ? atField.label : "First run"}
                {!once && <span className="task-optional"> (optional)</span>}
              </label>
              <input
                id={ids.at}
                type="datetime-local"
                value={at}
                onChange={(event) => setAt(event.target.value)}
                className="hud-input font-mono task-datetime"
                {...invalidProps("task.at")}
              />
              <FieldError id={`${ids.at}-error`} text={problemAt("task.at")} />
              {!once && <p className="task-hint m-0">Without one, it first runs now.</p>}
            </div>
          )}
          {queryField && shownFor(form, queryField.key, trigger) && (
            <div className="task-field task-field-grow">
              <label htmlFor={ids.query} className="task-field-label">
                {queryField.label}
              </label>
              <input
                id={ids.query}
                type="text"
                value={query}
                placeholder="from:school.nl"
                onChange={(event) => setQuery(event.target.value)}
                className="hud-input font-mono"
                {...invalidProps("task.query")}
              />
              <FieldError id={`${ids.query}-error`} text={problemAt("task.query")} />
              <p className="task-hint m-0">A Gmail query, as you would type it in Gmail.</p>
            </div>
          )}
        </div>

        <div className="task-switches">
          {waitField && (
            <SwitchRow
              id={ids.wait}
              label={waitField.label}
              note={waitField.note ?? "Runs once you've been away for a while."}
              checked={waitForIdle}
              onChange={setWaitForIdle}
            />
          )}
          {scopeField && gmail && (
            <SwitchRow
              id={ids.gmail}
              label={`${scopeField.label} ${gmail.label}`}
              note={gmail.note}
              checked={readsGmail}
              onChange={setReadsGmail}
              problem={problemAt("task.scope")}
            />
          )}
        </div>
        {refused && refused.key === undefined && <FieldError id={ids.error} text={refused.text} />}

        <div className="task-editor-actions">
          <button type="submit" disabled={disabled || saving} className="hud-button hud-button-primary">
            Create
          </button>
          <button type="button" onClick={onCancel} className="hud-button">
            Cancel
          </button>
        </div>
      </div>
    </form>
  );
}

function SwitchRow({
  id,
  label,
  note,
  checked,
  onChange,
  problem,
}: {
  id: string;
  label: string;
  note?: string;
  checked: boolean;
  onChange: (on: boolean) => void;
  problem?: string;
}) {
  return (
    <div className="task-switch-row">
      <div className="min-w-0 flex-1 text-sm">
        <label htmlFor={id}>{label}</label>
        {note && (
          <span id={`${id}-note`} className="task-hint block">
            {note}
          </span>
        )}
      </div>
      <input
        id={id}
        type="checkbox"
        role="switch"
        checked={checked}
        aria-checked={checked}
        aria-invalid={problem ? true : undefined}
        aria-describedby={[note && `${id}-note`, problem && `${id}-error`].filter(Boolean).join(" ") || undefined}
        onChange={(event) => onChange(event.target.checked)}
        className="settings-switch"
      />
      {problem && <FieldError id={`${id}-error`} text={problem} />}
    </div>
  );
}

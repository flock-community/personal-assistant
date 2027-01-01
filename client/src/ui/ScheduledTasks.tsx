import { useEffect, useId, useLayoutEffect, useRef, useState, type FormEvent, type ReactNode, type Ref } from "react";
import type { FeatureAction, FeatureField, FeatureFieldInput, FeatureView } from "../capture/port";
import { ConfirmDialog } from "./ConfirmDialog";
import { FieldRow, type FeatureOutcome } from "./FeaturesView";
import { DateTimeField } from "./DateTimeField";
import { Icon } from "./Icon";
import { inputs, invalid, refusedKey, type Draft } from "./features";
import { motionToken, prefersReducedMotion } from "./motion";
import {
  added,
  keysOf,
  scheduledTasks,
  shownFor,
  taskInputs,
  titleOf,
  valuesOf,
  type Part,
  type ScheduledTask,
  type TriggerKind,
} from "./scheduled";

const TRIGGER_ICONS: Record<TriggerKind, "alarm" | "repeat" | "mail" | "spark"> = {
  time: "alarm",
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

/**
 * The words of a text that fit the line clamp of the element around it, ending in "…" after a whole word. The clamp
 * alone ends its last line mid-word. The element's own aria-label and title carry the whole text.
 */
function FitText({ text }: { text: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [shown, setShown] = useState(text);
  useLayoutEffect(() => {
    const box = ref.current?.parentElement;
    if (!box) return;
    const fit = () => {
      const probe = box.cloneNode(false) as HTMLElement;
      Object.assign(probe.style, { position: "absolute", visibility: "hidden", width: `${box.clientWidth}px` });
      probe.removeAttribute("id");
      box.parentElement?.appendChild(probe);
      const fits = (candidate: string) => {
        probe.textContent = candidate;
        return probe.scrollHeight <= probe.clientHeight + 1;
      };
      const words = text.split(/\s+/);
      const cut = (count: number) => `${words.slice(0, count).join(" ").replace(/[\s,;:.]+$/, "")}…`;
      const whole = fits(text);
      let low = 1;
      let high = words.length - 1;
      if (!whole)
        while (low < high) {
          const middle = Math.ceil((low + high) / 2);
          if (fits(cut(middle))) low = middle;
          else high = middle - 1;
        }
      probe.remove();
      setShown(whole ? text : cut(low));
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(box);
    return () => observer.disconnect();
  }, [text]);
  return <span ref={ref}>{shown}</span>;
}

type Save = (values: FeatureFieldInput[]) => Promise<FeatureOutcome>;
type Act = (action: FeatureAction) => Promise<FeatureOutcome>;

/** What came of a Run now, said on the card it was asked on. A failed run is shown as the failed chip, beside the schedule. */
type Result = { tone: "ok" | "quiet" | "danger"; text: string; failedRun?: boolean };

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
 * The Settings of Scheduled tasks (ADR 0080): the user's tasks as a list of cards, each with its own switch, Run now,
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

/** A task's action, as a bordered button with its icon and its word, so it never reads as text or as a field. */
function ActionButton({
  icon,
  label,
  tip,
  text,
  onClick,
  disabled,
  pending = false,
  expanded,
  controls,
  danger = false,
  buttonRef,
}: {
  icon: "play" | "pencil" | "trash";
  label: string;
  tip: string;
  text: string;
  onClick: () => void;
  disabled: boolean;
  pending?: boolean;
  expanded?: boolean;
  controls?: string;
  danger?: boolean;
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
      className={`hud-button sched-action ${danger ? "hud-button-danger sched-action-delete" : ""}`}
    >
      {pending ? <span aria-hidden="true" className="indicator-ring" /> : <Icon name={icon} />}
      <span aria-hidden="true">{text}</span>
    </button>
  );
}

/** A task's switch with its state in words beside it; its name stays the task's, as the list's switches are named. */
function TaskSwitch({
  title,
  on,
  disabled,
  onChange,
}: {
  title: string;
  on: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="task-switch">
      <span aria-hidden="true" className="task-switch-word" data-on={on || undefined}>
        {on ? "On" : "Off"}
      </span>
      <input
        type="checkbox"
        role="switch"
        aria-label={title}
        title={`Turn ${on ? "off" : "on"}: ${title}`}
        checked={on}
        aria-checked={on}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
        className="settings-switch"
      />
    </label>
  );
}

/** What a task does, as text to read: its Edit button is the way to change it. */
function PromptPreview({ text }: { text: string }) {
  return text.trim() === "" ? null : (
    <blockquote className="task-prompt">
      <span className="task-prompt-label">Prompt</span>
      <span className="task-prompt-text">{text.trim()}</span>
    </blockquote>
  );
}

/**
 * What a run or a switch just did, said in the meta line in place of the schedule, so the card keeps its height. A live
 * region is only read out when it changes, so it is always there, empty while there is nothing to say.
 */
function RunStatus({ result }: { result?: Result }) {
  if (result?.failedRun)
    return (
      <span role="status" className="sr-only">
        {result.text}
      </span>
    );
  return (
    <span role="status" className={result ? `task-meta-text task-run-status task-result-${result.tone}` : undefined}>
      {result && (
        <span key={result.text} className="task-arrive">
          <Icon name={result.tone === "danger" ? "warning" : result.tone === "ok" ? "check" : "clock"} className="h-3 w-3" />
          {result.text}
        </span>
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

/** A switch shows the value it is being saved as until the save ends; a refusal shows on the card. */
function useSwitch(key: string, value: boolean, onSave: Save, setResult: (result: Result | undefined) => void) {
  const [switching, setSwitching] = useState<boolean | undefined>(undefined);

  async function toggle(next: boolean) {
    setSwitching(next);
    setResult(undefined);
    const outcome = await onSave([{ key, value: String(next) }]);
    setSwitching(undefined);
    if (!outcome.ok) setResult({ tone: "danger", text: outcome.problem });
  }

  return { on: switching ?? value, busy: switching !== undefined, toggle };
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
  const [opened, setOpened] = useState(0);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useFadingResult();
  const { on, busy, toggle } = useSwitch(task.switchKey, task.on, onSave, setResult);
  const edit = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  const editorId = useId();

  function open() {
    setOpened((count) => count + 1);
    setEditing(true);
  }

  function close() {
    setEditing(false);
    requestAnimationFrame(() => edit.current?.focus());
  }

  async function save(values: FeatureFieldInput[]): Promise<FeatureOutcome> {
    const outcome = await onSave(values);
    if (outcome.ok) close();
    return outcome;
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
        : { tone: ranTone(outcome.code), text: outcome.problem, failedRun: ranTone(outcome.code) === "danger" },
    );
  }

  const shown = result ?? (problem ? { tone: "danger" as const, text: problem } : undefined);
  const status: Result | undefined = running ? { tone: "quiet", text: "Running…" } : shown;
  const failedNow = status?.failedRun ? status.text : undefined;
  const why = failedNow ?? (task.failure && `Why: ${task.failure}`);
  const showsFailed = !running && (failedNow !== undefined || (task.failed && status?.tone !== "danger"));
  const showsSchedule = !status || failedNow !== undefined;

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
            <h4 id={titleId} className="task-title m-0" aria-label={task.title} title={task.title}>
              <FitText text={task.title} />
            </h4>
            <p className="task-meta m-0">
              {task.builtIn && <span className="hud-chip">Built-in</span>}
              {showsFailed && (
                <span className="hud-chip task-chip-failed" title={why} data-arrived={failedNow ? true : undefined}>
                  <Icon name="warning" className="h-3 w-3" />
                  Last run failed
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
              {showsSchedule && (
                <MetaText
                  parts={[...task.meta, ...(task.lastRun && !task.failed && !failedNow ? [`last run: ${task.lastRun}`] : [])]}
                />
              )}
              <RunStatus result={status} />
            </p>
            {showsFailed && task.failure && !failedNow && <p className="task-why m-0">Why: {task.failure}</p>}
          </div>
          <TaskSwitch title={task.title} on={on} disabled={disabled || busy} onChange={(next) => void toggle(next)} />
        </div>
        {!editing && (
          <PromptPreview
            text={task.title === titleOf(task.prompt) ? task.prompt.trim().split("\n").slice(1).join("\n") : task.prompt}
          />
        )}
        <div className="task-foot">
          {task.run && (
            <ActionButton
              icon="play"
              label={`${task.run.label}: ${task.title}`}
              tip={RUN_TIP}
              text="Run now"
              pending={running}
              disabled={disabled || !task.run.enabled}
              onClick={() => void run()}
            />
          )}
          <ActionButton
            icon="pencil"
            label={`Edit: ${task.title}`}
            tip="Edit the prompt and the schedule"
            text="Edit"
            expanded={editing}
            controls={editorId}
            disabled={disabled}
            buttonRef={edit}
            onClick={() => (editing ? close() : open())}
          />
          {task.remove && (
            <ActionButton
              icon="trash"
              label={`${task.remove.label}: ${task.title}`}
              tip="Delete this task and its runs"
              text="Delete"
              danger
              disabled={disabled || !task.remove.enabled}
              onClick={onDelete}
            />
          )}
        </div>
        <Collapsible open={editing}>
          <div id={editorId}>
            {opened > 0 && (
              <TaskForm
                key={opened}
                view={view}
                fields={task.fields}
                keys={keysOf(task.id)}
                label={`Edit: ${task.title}`}
                submit="Save"
                disabled={disabled}
                onSave={save}
                onCancel={close}
              />
            )}
          </div>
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
  const { on: own, busy, toggle } = useSwitch(model.switchKey, model.on, onSave, setResult);
  const edit = useRef<HTMLButtonElement>(null);
  const titleId = useId();
  const editorId = useId();
  const title = model.title;
  const status: Result | undefined = running ? { tone: "quiet", text: "Running…" } : result;
  const on = view.on && own;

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
      <article aria-labelledby={titleId} className="hud-frame task-card" data-on={on || undefined} data-open={editing || undefined}>
        <div className="task-card-head">
          <span className="task-glyph" aria-hidden="true">
            <Icon name="reactor" />
          </span>
          <div className="task-main">
            <h4 id={titleId} className="task-title m-0">
              {title}
            </h4>
            <p className="task-meta m-0">
              <span className="hud-chip">Built-in</span>
              {!status && (
                <>
                  <span className="task-meta-text task-state-line">
                    <span aria-hidden="true" className="task-state-dot" data-on={on || undefined} />
                    {!own ? "Off" : view.on ? `Runs while ${view.name} is on` : `Off: runs once ${view.name} is on`}
                  </span>
                  <span className="task-meta-text task-meta-line">
                    A brief of what changed{every.length > 0 ? `, ${every.join(" ")}` : ""}
                  </span>
                </>
              )}
              <RunStatus result={status} />
            </p>
          </div>
          <TaskSwitch title={title} on={own} disabled={disabled || busy} onChange={(next) => void toggle(next)} />
        </div>
        <div className="task-foot">
          {model.run && (
            <ActionButton
              icon="play"
              label={`${model.run.label}: ${title}`}
              tip={RUN_TIP}
              text="Run now"
              pending={running}
              disabled={disabled || !model.run.enabled}
              onClick={() => void run()}
            />
          )}
          <ActionButton
            icon="pencil"
            label={`Edit: ${title}`}
            tip="Edit what it reads and how often it runs"
            text="Edit"
            expanded={editing}
            controls={editorId}
            disabled={disabled}
            buttonRef={edit}
            onClick={() => (editing ? close() : setEditing(true))}
          />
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
 * A few settings saved on their own, with Save and Cancel always in view, so it is plain how they save. With `onDone`
 * (inside a card's editor) they close it; without, they wait, disabled, until something changed.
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
      <div className="task-editor-actions">
        <button
          type="submit"
          disabled={disabled || saving || anyInvalid || (!onDone && changes.length === 0)}
          className="hud-button hud-button-primary"
        >
          Save
        </button>
        <button
          type="button"
          disabled={!onDone && changes.length === 0}
          onClick={cancel}
          className="hud-button"
        >
          Cancel
        </button>
        {covers && <span className="text-xs text-muted">{covers}</span>}
        <span role="status" className="saved-note text-xs">
          {saved && changes.length === 0 ? "Saved." : ""}
        </span>
      </div>
    </form>
  );
}

/** The form for a new task, in a card of its own. */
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
  return (
    <div className="hud-frame task-card task-new">
      <div className="task-new-head">
        <span className="task-glyph" aria-hidden="true">
          <Icon name="plus" />
        </span>
        <h4 className="task-new-title m-0">New task</h4>
      </div>
      <TaskForm
        view={view}
        fields={form}
        keys={keysOf()}
        label="New task"
        submit="Create"
        disabled={disabled}
        onSave={onCreate}
        onCancel={onCancel}
      />
    </div>
  );
}

/**
 * The form of a task, new or one that exists: the same parts, as the backend gives them. The trigger picks which of
 * At and Mail query it asks for. A built-in task has only its prompt, so only that is drawn.
 */
function TaskForm({
  view,
  fields,
  keys,
  label,
  submit: submitLabel,
  disabled,
  onSave,
  onCancel,
}: {
  view: FeatureView;
  fields: FeatureField[];
  keys: Record<Part, string>;
  label: string;
  submit: string;
  disabled: boolean;
  onSave: Save;
  onCancel: () => void;
}) {
  const field = (part: Part) => fields.find((each) => each.key === keys[part]);
  const nameField = field("name");
  const promptField = field("prompt");
  const triggerField = field("trigger");
  const atField = field("at");
  const queryField = field("query");
  const waitField = field("wait");
  const scopeField = field("scope");
  const actsField = field("acts");
  const gmail = scopeField?.options[0];
  const existing = keys.prompt !== keysOf().prompt;

  const [initial] = useState(() => valuesOf(fields, keys));
  const [name, setName] = useState(initial.name);
  const [prompt, setPrompt] = useState(initial.prompt);
  const [trigger, setTrigger] = useState(initial.trigger);
  const [at, setAt] = useState(initial.at);
  const [query, setQuery] = useState(initial.query);
  const [waitForIdle, setWaitForIdle] = useState(initial.waitForIdle);
  const [readsGmail, setReadsGmail] = useState(gmail !== undefined && initial.scope.includes(gmail.value));
  const [acts, setActs] = useState(initial.acts);
  const [refused, setRefused] = useState<Refusal | undefined>(undefined);
  const [saving, setSaving] = useState(false);
  const ids: Record<Part | "error", string> = {
    name: useId(),
    prompt: useId(),
    trigger: useId(),
    at: useId(),
    query: useId(),
    wait: useId(),
    scope: useId(),
    acts: useId(),
    error: useId(),
  };
  const partOf = (key?: string) => (Object.keys(keys) as Part[]).find((part) => keys[part] === key);
  const first = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  useEffect(() => {
    requestAnimationFrame(() => first.current?.focus());
  }, []);

  const problemAt = (part: Part) => (refused?.key === keys[part] ? refused.text : undefined);
  const invalidProps = (part: Part) =>
    problemAt(part) ? { "aria-invalid": true as const, "aria-describedby": `${ids[part]}-error` } : {};

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    const scope = readsGmail && gmail ? [gmail.value] : [];
    const outcome = await onSave(
      taskInputs(fields, keys, { name: name.trim(), prompt, trigger, at, query, waitForIdle, scope, acts }),
    );
    setSaving(false);
    if (outcome.ok) return;
    const refusedNow = refusal(outcome, view);
    setRefused(refusedNow);
    const part = partOf(refusedNow.key);
    if (part) requestAnimationFrame(() => document.getElementById(ids[part])?.focus());
  }

  const once = trigger === "once";
  const atLabel = once ? atField?.label : existing ? "Next run" : "First run";

  return (
    <form onSubmit={(event) => void submit(event)} noValidate aria-label={label} className="task-editor">
      {nameField && (
        <div className="task-field">
          <label htmlFor={ids.name} className="task-field-label">
            {nameField.label.replace(" (optional)", "")}
            <span className="task-optional"> (optional)</span>
          </label>
          <input
            ref={first}
            id={ids.name}
            type="text"
            value={name}
            maxLength={60}
            onChange={(event) => setName(event.target.value)}
            className="hud-input task-name-input"
            {...invalidProps("name")}
          />
          <FieldError id={`${ids.name}-error`} text={problemAt("name")} />
          {nameField.note && <p className="task-hint m-0">{nameField.note}</p>}
        </div>
      )}
      <div className="task-field">
        <label htmlFor={ids.prompt} className="task-field-label">
          {promptField?.label ?? "What it does"}
        </label>
        <textarea
          ref={nameField ? undefined : first}
          id={ids.prompt}
          rows={3}
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
          className="hud-input task-textarea"
          {...invalidProps("prompt")}
        />
        <FieldError id={`${ids.prompt}-error`} text={problemAt("prompt")} />
        {promptField?.note && <p className="task-hint m-0">{promptField.note}</p>}
      </div>

      {(triggerField || atField || queryField) && (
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
                {...invalidProps("trigger")}
              >
                {triggerField.options.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
              <FieldError id={`${ids.trigger}-error`} text={problemAt("trigger")} />
            </div>
          )}
          {atField && shownFor(fields, keys, "at", trigger) && (
            <div className="task-field">
              <label htmlFor={ids.at} className="task-field-label">
                {atLabel}
                {!once && <span className="task-optional"> (optional)</span>}
              </label>
              <DateTimeField
                id={ids.at}
                label={atLabel ?? "At"}
                value={at}
                onChange={setAt}
                invalid={problemAt("at") !== undefined}
                describedBy={[problemAt("at") && `${ids.at}-error`, `${ids.at}-hint`].filter(Boolean).join(" ")}
              />
              <FieldError id={`${ids.at}-error`} text={problemAt("at")} />
              <p id={`${ids.at}-hint`} className="task-hint m-0">
                {once ? "" : existing ? "It repeats from this time. " : "Without one, it first runs an hour, day or week from now. "}
                Type it as <span className="whitespace-nowrap">2026-12-20 19:00</span>, or pick one.
              </p>
            </div>
          )}
          {queryField && shownFor(fields, keys, "query", trigger) && (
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
                {...invalidProps("query")}
              />
              <FieldError id={`${ids.query}-error`} text={problemAt("query")} />
              <p className="task-hint m-0">A Gmail query, as you would type it in Gmail.</p>
            </div>
          )}
        </div>
      )}

      {actsField && (
        <div className="task-field">
          <label htmlFor={ids.acts} className="task-field-label">
            {actsField.label}
          </label>
          <select
            id={ids.acts}
            value={acts}
            onChange={(event) => setActs(event.target.value)}
            className="hud-input task-select"
            {...invalidProps("acts")}
          >
            {actsField.options.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
          <FieldError id={`${ids.acts}-error`} text={problemAt("acts")} />
          {actsField.note && <p className="task-hint m-0">{actsField.note}</p>}
        </div>
      )}

      {(waitField || (scopeField && gmail)) && (
        <div className="task-switches">
          {waitField && (
            <SwitchRow
              id={ids.wait}
              label={waitField.label}
              note={waitField.note}
              checked={waitForIdle}
              onChange={setWaitForIdle}
            />
          )}
          {scopeField && gmail && (
            <SwitchRow
              id={ids.scope}
              label={`${scopeField.label} ${gmail.label}`}
              note={gmail.note}
              checked={readsGmail}
              onChange={setReadsGmail}
              problem={problemAt("scope")}
            />
          )}
        </div>
      )}
      {refused && partOf(refused.key) === undefined && <FieldError id={ids.error} text={refused.text} />}

      <div className="task-editor-actions">
        <button type="submit" disabled={disabled || saving} className="hud-button hud-button-primary">
          {submitLabel}
        </button>
        <button type="button" onClick={onCancel} className="hud-button">
          Cancel
        </button>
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

import { useId, useRef, useState, type KeyboardEvent } from "react";
import type { Matter } from "../capture/port";
import { FeatureOff, TurnOnFeature, type OptionalFeature } from "./FeatureOff";
import { LoadError, type FeatureOutcome } from "./FeaturesView";
import { Icon } from "./Icon";
import { LoadingRows } from "./LoadingRows";
import { CopyText } from "./Transcript";
import { actText, answerText, dueText, eventAt, grouped, mailOf, sourceHref, sweepText, type MattersState } from "./matters";

const OFF = "The chief of staff is off";
/** How many closed decisions show before Show all. */
const CLOSED_SHOWN = 5;

/**
 * The decisions (ADR 0102): what is stuck on the user, each with its options and a recommendation, as a view in the menu
 * while the chief of staff is on. Reached at its address while it is off, it says so and offers to turn it on.
 */
export function DecisionsView({
  feature,
  matters,
  onRetry,
  onTurnOn,
  onOpenFeature,
}: {
  feature: OptionalFeature;
  matters: MattersState;
  onRetry: () => Promise<void>;
  onTurnOn: () => Promise<FeatureOutcome>;
  /** The Feature on the Features page: its Settings, Privacy and switch. */
  onOpenFeature: () => void;
}) {
  const view = feature.read ? feature.view : undefined;
  return (
    <article aria-labelledby="view-title-decisions" className="page text-ink">
      <div className="view-head">
        <h2 id="view-title-decisions" className="page-heading page-heading-repeat">
          Decisions
        </h2>
        {view?.on && <Head matters={matters} onOpenFeature={onOpenFeature} />}
      </div>
      {"error" in feature ? (
        <LoadError text={feature.error} onRetry={onRetry} />
      ) : !feature.read ? (
        <Loading />
      ) : !view ? (
        <FeatureOff icon="decide" title={OFF} text="This build of the assistant has no chief of staff." />
      ) : !view.on ? (
        <TurnOnFeature icon="decide" title={OFF} view={view} onTurnOn={onTurnOn} onOpenFeature={onOpenFeature} />
      ) : matters.list ? (
        <Decisions matters={matters} list={matters.list.matters} />
      ) : matters.problem ? (
        <LoadError text={matters.problem} onRetry={matters.refresh} />
      ) : (
        <Loading />
      )}
    </article>
  );
}

function Loading() {
  return (
    <LoadingRows
      label="Loading the decisions."
      count={2}
      className="flex flex-col gap-2"
      row={
        <div className="flex flex-col gap-3 border border-line-soft p-4">
          <span className="skeleton h-5 w-3/5" />
          <span className="skeleton h-3 w-4/5" />
          <span className="skeleton h-12 w-full" />
        </div>
      }
    />
  );
}

function Head({ matters, onOpenFeature }: { matters: MattersState; onOpenFeature: () => void }) {
  const [looking, setLooking] = useState(false);
  const [said, setSaid] = useState<string>();
  const last = matters.list?.last;

  async function look() {
    setLooking(true);
    setSaid(undefined);
    setSaid(await matters.look());
    setLooking(false);
  }

  const status = looking
    ? "Looking through your tasks, notes and calendar…"
    : (said ?? (last ? `${new Date(last.at).toLocaleString()}: ${sweepText(last)}` : "It has not looked yet."));
  return (
    <>
      <button type="button" disabled={looking} onClick={() => void look()} className="hud-button">
        <Icon name="search" />
        Look now
      </button>
      <button type="button" onClick={onOpenFeature} className="hud-button hud-button-quiet">
        Settings
      </button>
      <p role="status" className={`m-0 min-w-0 flex-1 basis-48 text-xs ${looking ? "text-pending" : "text-muted"}`}>
        {status}
      </p>
    </>
  );
}

function Decisions({ matters, list }: { matters: MattersState; list: Matter[] }) {
  const { decide, waiting, closed } = grouped(list);
  const [all, setAll] = useState(false);
  const shown = all ? closed : closed.slice(0, CLOSED_SHOWN);
  return (
    <div className="decisions">
      {matters.problem && (
        <p role="alert" className="m-0 text-sm text-danger">
          {matters.problem}
        </p>
      )}
      {decide.length === 0 && (
        <div className="decisions-clear">
          <p className="decision-title">Nothing waits for you</p>
          <p className="m-0 text-sm text-muted">When something is stuck on a decision of yours, it appears here.</p>
        </div>
      )}
      {decide.length > 0 && <Group title="Decide" matters={decide} actions={matters} />}
      {waiting.length > 0 && <Group title="Waiting for others" matters={waiting} actions={matters} />}
      {closed.length > 0 && (
        <section aria-labelledby="decisions-closed">
          <h3 id="decisions-closed" className="hud-label m-0 mb-3">
            Recently closed
          </h3>
          <ul className="decisions-closed">
            {shown.map((matter) => (
              <Closed key={matter.id} matter={matter} onReopen={() => matters.reopen(matter.id)} />
            ))}
          </ul>
          {!all && closed.length > CLOSED_SHOWN && (
            <button type="button" onClick={() => setAll(true)} className="hud-button hud-button-quiet mt-2">
              Show all {closed.length}
            </button>
          )}
        </section>
      )}
    </div>
  );
}

function Group({ title, matters, actions }: { title: string; matters: Matter[]; actions: MattersState }) {
  const id = useId();
  return (
    <section aria-labelledby={id}>
      <h3 id={id} className="hud-label m-0 mb-3">
        {title} <span className="tasks-count">{matters.length}</span>
      </h3>
      <div className="flex flex-col gap-4">
        {matters.map((matter) => (
          <Decision key={matter.id} matter={matter} actions={actions} />
        ))}
      </div>
    </section>
  );
}

function Sources({ matter }: { matter: Matter }) {
  return (
    <ul aria-label="Comes from" className="decision-sources">
      {matter.sources.map((source, index) => {
        const href = sourceHref(source);
        const name = `${source.kind === "SOURCE" ? "From" : source.kind[0] + source.kind.slice(1).toLowerCase()}: ${source.label}`;
        return <li key={index}>{href ? <a href={href}>{name}</a> : name}</li>;
      })}
    </ul>
  );
}

/** The choice: a position in the options, or the user's own words. */
type Choice = number | "own";

function Decision({ matter, actions }: { matter: Matter; actions: MattersState }) {
  const id = useId();
  const field = useRef<HTMLTextAreaElement>(null);
  const [choice, setChoice] = useState<Choice>();
  const [text, setText] = useState("");
  const [message, setMessage] = useState("");
  const [writing, setWriting] = useState(false);
  const [when, setWhen] = useState({ day: matter.due ?? "", from: "", until: "" });
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const due = matter.due ? dueText(matter.due, new Date()) : undefined;
  const option = typeof choice === "number" ? matter.options[choice] : undefined;
  const event = option?.act === "PLAN_EVENT" ? eventAt(when.day, when.from, when.until) : undefined;
  const ready =
    choice !== undefined &&
    !writing &&
    (choice !== "own" || text.trim() !== "") &&
    (option?.act !== "WRITE_MESSAGE" || message.trim() !== "") &&
    (option?.act !== "PLAN_EVENT" || event !== undefined);

  // Closed, the card leaves the list: nothing is set on it then.
  async function act(work: () => Promise<string | undefined>) {
    if (busy) return;
    setBusy(true);
    setProblem(undefined);
    const failed = await work();
    setBusy(false);
    setProblem(failed);
  }

  const answer = () =>
    void act(() =>
      actions.answer(matter.id, {
        option: typeof choice === "number" ? choice : undefined,
        text: text.trim() || undefined,
        message: option?.act === "WRITE_MESSAGE" ? message.trim() : undefined,
        event,
      }),
    );

  async function write() {
    if (typeof choice !== "number") return;
    setWriting(true);
    setProblem(undefined);
    const written = await actions.write(matter.id, choice, text.trim() || undefined);
    setWriting(false);
    if ("text" in written) setMessage(written.text);
    else setProblem(written.problem);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
    event.preventDefault();
    if (ready) answer();
    else if (option?.act === "WRITE_MESSAGE" && !writing) void write();
  }

  const radio = (value: Choice, label: string, body?: React.ReactNode) => (
    <label key={value} className="decision-option" data-picked={choice === value || undefined}>
      <input
        type="radio"
        name={`${id}-choice`}
        checked={choice === value}
        disabled={busy || writing}
        onChange={() => {
          setChoice(value);
          setMessage("");
          if (value === "own") requestAnimationFrame(() => field.current?.focus());
        }}
      />
      <span className="min-w-0 flex-1">
        <span className="decision-option-label">{label}</span>
        {value !== "own" && value === matter.recommended && <span className="decision-recommended">Recommended</span>}
        {body}
      </span>
    </label>
  );

  return (
    <section aria-labelledby={`${id}-title`} className="decision">
      <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <h4 id={`${id}-title`} className="decision-title flex-1 basis-64">
          {matter.title}
        </h4>
        {due && <span className={`text-sm ${due.pressing ? "text-danger" : "text-muted"}`}>{due.text}</span>}
      </div>
      {matter.waitingFor && <p className="m-0 text-sm text-muted">Waiting for {matter.waitingFor}</p>}
      {matter.context && <p className="decision-context">{matter.context}</p>}
      <Sources matter={matter} />
      <div role="radiogroup" aria-labelledby={`${id}-title`} className="decision-options">
        {matter.options.map((each, index) =>
          radio(
            index,
            each.label,
            <>
              {each.consequence && <span className="decision-consequence">{each.consequence}</span>}
              {index === matter.recommended && matter.reason && (
                <span className="decision-consequence">Why: {matter.reason}</span>
              )}
            </>,
          ),
        )}
        {radio("own", "Something else")}
      </div>
      {choice !== undefined && (
        <div className="flex flex-col gap-2">
          <label htmlFor={`${id}-text`} className="text-sm text-muted">
            {choice === "own"
              ? "Your answer"
              : option?.act === "WRITE_MESSAGE"
                ? "What should it also say? You can leave this empty"
                : "Add something, if you like"}
          </label>
          <textarea
            id={`${id}-text`}
            ref={field}
            rows={2}
            maxLength={2000}
            value={text}
            disabled={busy}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={onKeyDown}
            className="hud-input w-full"
          />
        </div>
      )}
      {option?.act === "WRITE_MESSAGE" && (
        <div className="flex flex-col gap-2">
          <label htmlFor={`${id}-message`} className="text-sm text-muted">
            The message
          </label>
          <textarea
            id={`${id}-message`}
            rows={message ? 7 : 3}
            maxLength={10_000}
            value={message}
            disabled={busy || writing}
            placeholder={writing ? "Writing…" : "Let the assistant write it, or write it yourself"}
            onChange={(change) => setMessage(change.target.value)}
            className="hud-input w-full"
          />
          <div className="flex flex-wrap items-center gap-2">
            <button type="button" disabled={busy || writing} onClick={() => void write()} className="hud-button">
              {writing ? "Writing…" : message ? "Write it again" : "Write it for me"}
            </button>
            {message && !writing && <CopyText text={message} what="message" />}
          </div>
        </div>
      )}
      {option?.act === "PLAN_EVENT" && (
        <fieldset disabled={busy} className="m-0 flex flex-wrap items-end gap-2 border-0 p-0">
          <legend className="mb-2 p-0 text-sm text-muted">When? Without a time it takes the whole day</legend>
          {(["day", "from", "until"] as const).map((part) => (
            <label key={part} className="flex flex-col gap-1 text-sm text-muted">
              {part[0]!.toUpperCase() + part.slice(1)}
              <input
                type={part === "day" ? "date" : "time"}
                value={when[part]}
                onChange={(change) => setWhen({ ...when, [part]: change.target.value })}
                className="hud-input text-ink"
              />
            </label>
          ))}
        </fieldset>
      )}
      {choice !== undefined && <p className="m-0 text-sm text-muted">{actText(matter, option)}</p>}
      {problem && (
        <p role="alert" className="m-0 text-sm break-words text-danger">
          {problem}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" disabled={!ready || busy} onClick={answer} className="hud-button hud-button-primary">
          {busy ? "Saving…" : "Answer"}
        </button>
        <button
          type="button"
          disabled={busy || writing}
          onClick={() => void act(() => actions.dismiss(matter.id))}
          className="hud-button hud-button-quiet"
        >
          Needs no decision
        </button>
      </div>
    </section>
  );
}

const STATES = { OPEN: "", ANSWERED: "Answered", DISMISSED: "No decision needed", SETTLED: "Settled by itself" };

function Closed({ matter, onReopen }: { matter: Matter; onReopen: () => Promise<string | undefined> }) {
  const [problem, setProblem] = useState<string>();
  const answer = answerText(matter);
  const mail = matter.answerMessage ? mailOf(matter) : undefined;
  return (
    <li>
      <div className="min-w-0 flex-1">
        <p className="m-0 font-medium break-words">{matter.title}</p>
        <p className="m-0 text-sm break-words text-muted">
          {STATES[matter.state]}
          {answer && `: ${answer}`}
          {matter.state !== "DISMISSED" && matter.outcome && ` · ${matter.outcome}`}
        </p>
        {problem && (
          <p role="alert" className="m-0 text-sm text-danger">
            {problem}
          </p>
        )}
      </div>
      {mail && (
        <a href={sourceHref(mail)} className="hud-button hud-button-quiet">
          Open the mail
        </a>
      )}
      {matter.answerMessage && <CopyText text={matter.answerMessage} what="message" />}
      {matter.state === "DISMISSED" && (
        <button
          type="button"
          aria-label={`Put back: ${matter.title}`}
          onClick={() => void onReopen().then(setProblem)}
          className="hud-button hud-button-quiet"
        >
          Put back
        </button>
      )}
    </li>
  );
}

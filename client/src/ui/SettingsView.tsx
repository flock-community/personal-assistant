import {
  Fragment,
  useEffect,
  useId,
  useState,
  type FormEvent,
  type ReactNode,
} from "react";
import type { DownloadableModels, HarnessValues, HarnessView, ModelList } from "../capture/port";
import { ModelControl } from "./ModelControl";
import { ModelDownloads } from "./ModelDownloads";
import type { Outcome } from "./EraseView";
import { InfoNote } from "./InfoDot";
import { LoadError } from "./FeaturesView";
import { LoadingRows } from "./LoadingRows";
import { NameControl } from "./NameControl";
import {
  SECTIONS,
  changes,
  draftOf,
  formatValue,
  refusedKey,
  type Draft,
  type Field,
} from "./settings";
import { ExtensionSections, type SyncActions } from "./ExtensionSection";
import { ModesSection, type ModeActions } from "./ModesSection";

const FIXED_LABELS: Record<string, string> = {
  "inference.engine": "Inference engine",
  "inference.base_url": "Model server",
  "inference.embedding_base_url": "Embedding server",
  "inference.model": "Model at start",
  "inference.embedding_model": "Embedding model",
  "notebook.path": "Notebook folder",
  "connectors.web_search.url": "Web search (SearXNG)",
  "transcription.base_url": "Whisper server",
  "transcription.language": "Whisper language",
  "transcription.models_dir": "Whisper models folder",
};

function visible(field: Field, settings: HarnessValues): boolean {
  return field.key in settings;
}

/** The advanced fields on the page whose saved value is not the default: they open Advanced settings. */
function changedAdvanced(view: HarnessView): Field[] {
  return SECTIONS.flatMap((section) => section.fields).filter(
    (field) =>
      field.advanced &&
      visible(field, view.settings) &&
      view.overridden.includes(field.key),
  );
}

/** The badge on a setting that takes effect only when the backend restarts; the others apply from the next reply. */
function Restart() {
  return <span className="settings-badge settings-badge-restart">Restart</span>;
}

function FieldRow({
  field,
  view,
  draft,
  problem,
  onChange,
}: {
  field: Field;
  view: HarnessView;
  draft: Draft;
  problem?: string;
  onChange: (key: string, value: boolean | string) => void;
}) {
  const id = useId();
  const hintId = `${id}-hint`;
  const problemId = `${id}-problem`;
  const atRestart = view.atRestart.includes(field.key);
  const pending = view.restartPending.includes(field.key);
  const overridden = view.overridden.includes(field.key);
  const fallback = view.defaults[field.key];
  const raw = draft[field.key];
  const described =
    [field.hint ? hintId : "", problem ? problemId : ""]
      .filter(Boolean)
      .join(" ") || undefined;
  return (
    <div className="settings-row" data-key={field.key}>
      <div className="settings-label">
        <label htmlFor={id} className="text-ink">
          {field.label}
        </label>
        {atRestart && <Restart />}
        {overridden && (
          <span className="settings-badge settings-badge-changed">Changed</span>
        )}
      </div>
      <div className="settings-control">
        {field.kind === "switch" ? (
          <input
            id={id}
            type="checkbox"
            role="switch"
            checked={raw === true}
            aria-checked={raw === true}
            aria-describedby={described}
            onChange={(event) => onChange(field.key, event.target.checked)}
            className="settings-switch"
          />
        ) : (
          <span className="flex min-w-0 flex-1 items-center gap-2">
            <input
              id={id}
              type={field.kind === "text" ? "text" : "number"}
              inputMode={
                field.kind === "count"
                  ? "numeric"
                  : field.kind === "number"
                    ? "decimal"
                    : undefined
              }
              min={field.min}
              max={field.max}
              step={field.kind === "number" ? field.step : 1}
              value={typeof raw === "string" ? raw : ""}
              aria-invalid={problem ? true : undefined}
              aria-describedby={described}
              onChange={(event) => onChange(field.key, event.target.value)}
              className={`hud-input min-w-0 flex-1 text-sm ${field.kind === "text" ? "" : "font-mono"}`}
            />
            {field.unit && (
              <span className="w-[7ch] shrink-0 font-mono text-xs text-muted">{field.unit}</span>
            )}
          </span>
        )}
      </div>
      <div className="settings-notes text-xs text-muted">
        {field.hint && <span id={hintId}>{field.hint} </span>}
        {field.info && <InfoNote label={`More on ${field.label}`} text={field.info} />}
        {overridden && (
          <span>
            Default {formatValue(fallback)}.{" "}
            <button
              type="button"
              onClick={() =>
                onChange(
                  field.key,
                  field.kind === "switch"
                    ? fallback === true
                    : String(fallback ?? ""),
                )
              }
              className="settings-link"
              aria-label={`Use the default for ${field.label}`}
            >
              Use default
            </button>
          </span>
        )}
        {pending && (
          <span className="text-warn">
            {" "}
            Saved; applies when the backend restarts.
          </span>
        )}
        {problem && (
          <span id={problemId} role="alert" className="block text-danger">
            {problem}
          </span>
        )}
      </div>
    </div>
  );
}

/** The model switcher, saved on its own at once like the assistant's name. */
/** The chat model (ADR 0024): not a Harness Setting, so it switches on its own and does not wait for the settings to load. */
export interface ModelActions {
  /** Absent until the backend has listed the models once. */
  models?: ModelList;
  onList: () => Promise<unknown>;
  onSwitch: (name: string) => Promise<unknown>;
  onListDownloads: () => Promise<DownloadableModels>;
  onDownload: (name: string) => Promise<DownloadableModels>;
  onLogin: () => Promise<DownloadableModels>;
}

function ModelSection({ models, onList, onSwitch, onListDownloads, onDownload, onLogin }: ModelActions) {
  return (
    <section aria-label="Model" className="settings-section">
      <h3 className="hud-label m-0 mb-2 text-accent">Model</h3>
      <p className="m-0 mb-2 text-sm text-muted">
        Model used for replies. It applies from the next reply and holds until the
        assistant restarts.
      </p>
      <div className="settings-row">
        <div className="settings-label">
          <span className="text-ink">Reply model</span>
        </div>
        <div className="settings-control">
          <ModelControl models={models} onList={onList} onSwitch={onSwitch} />
        </div>
      </div>
      <ModelDownloads served={models} onList={onListDownloads} onDownload={onDownload} onLogin={onLogin} />
    </section>
  );
}

/**
 * The settings page (ADR 0036): the Harness Settings by config.toml's sections, with the tuning knobs under one
 * Advanced settings disclosure that opens itself while any of them is changed or invalid, and under Diagnostics the
 * configuration the client cannot change and whether each secret is set. A secret's value never reaches the client.
 */
export function SettingsView({
  view,
  loadError,
  onRetry,
  onSave,
  onReset,
  onRenameAssistant,
  model,
  modes,
  phone,
  updates,
  sync,
}: {
  view?: HarnessView;
  loadError?: string;
  /** Reads the settings again after `loadError`. */
  onRetry?: () => Promise<void>;
  onSave: (values: HarnessValues) => Promise<Outcome<HarnessView>>;
  onReset: () => Promise<Outcome<HarnessView>>;
  /** The assistant's name has its own route and store (ADR 0055); the page edits it there. */
  onRenameAssistant?: (name: string) => Promise<unknown>;
  /** The Modes have their own route and store (ADR 0043). */
  model?: ModelActions;
  modes?: ModeActions;
  /** The settings of the phone, in the Android app (ADR 0044): they do not need the backend. */
  phone?: ReactNode;
  /** The update channel (ADR 0091) and Restart, both of the app that runs the stack: they do not need the backend. */
  updates?: ReactNode;
  /**
   * The task Extensions that are not a Feature, such as one the build no longer ships (ADR 0046). The others, and Whisper
   * on the laptop, are on the Features page (ADR 0069).
   */
  sync?: SyncActions;
}) {
  const [shown, setShown] = useState<HarnessView | undefined>(view);
  const [draft, setDraft] = useState<Draft>(() =>
    view ? draftOf(view.settings) : {},
  );
  const [refused, setRefused] = useState<
    { key?: string; text: string } | undefined
  >(undefined);
  const [status, setStatus] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [confirmingReset, setConfirmingReset] = useState(false);
  useEffect(() => {
    if (!confirmingReset) return;
    const timer = setTimeout(() => setConfirmingReset(false), 4000);
    return () => clearTimeout(timer);
  }, [confirmingReset]);
  const [advancedOpen, setAdvancedOpen] = useState(() =>
    view ? changedAdvanced(view).length > 0 : false,
  );

  const { values, problems } = shown
    ? changes(draft, shown.settings)
    : { values: {}, problems: {} };
  const problemOf = (field: Field) =>
    problems[field.key] ??
    (refused?.key === field.key
      ? refused.text.slice(field.key.length + 2)
      : undefined);
  const advancedFields = shown
    ? SECTIONS.flatMap((section) => section.fields).filter(
        (field) => field.advanced && visible(field, shown.settings),
      )
    : [];
  const advancedProblems = advancedFields.filter(
    (field) => problemOf(field) !== undefined,
  ).length;

  useEffect(() => {
    if (!view) return;
    setShown(view);
    setDraft(draftOf(view.settings));
    if (changedAdvanced(view).length > 0) setAdvancedOpen(true);
  }, [view]);

  useEffect(() => {
    if (advancedProblems > 0) setAdvancedOpen(true);
  }, [advancedProblems]);

  const title = (
    <div className="view-head">
      <h2 id="view-title-settings" className="page-heading page-heading-repeat">
        Settings
      </h2>
    </div>
  );

  if (!shown) {
    return (
      <article aria-labelledby="view-title-settings" className="page text-ink">
        {title}
        {phone}
        {/* Keyed as in the loaded page, so an open model list stays open when the settings arrive. */}
        {model && <ModelSection key="model" {...model} />}
        <Fragment key="updates">{updates}</Fragment>
        {loadError ? (
          <LoadError text={loadError} onRetry={onRetry ?? (async () => {})} />
        ) : (
          <LoadingRows
            label="Loading settings."
            row={
              <div className="settings-row">
                <span className="skeleton h-4 w-2/5" />
                <span className="skeleton h-6 w-11" />
              </div>
            }
          />
        )}
      </article>
    );
  }

  const changed = Object.keys(values).length;
  const invalid = Object.keys(problems).length > 0;
  const dirty = changed > 0 || invalid;
  const advancedChanged = advancedFields.filter((field) =>
    shown.overridden.includes(field.key),
  ).length;

  const rows = (fields: Field[]) =>
    fields.map((field) => (
      <FieldRow
        key={field.key}
        field={field}
        view={shown}
        draft={draft}
        problem={problemOf(field)}
        onChange={edit}
      />
    ));

  const essentials = SECTIONS.map((section) => ({
    section,
    fields: section.fields.filter(
      (field) => !field.advanced && visible(field, shown.settings),
    ),
  })).filter(({ fields }) => fields.length > 0);
  const onTop = new Set(essentials.map(({ section }) => section.id));
  const advanced = SECTIONS.map((section) => ({
    section,
    fields: advancedFields.filter((field) => section.fields.includes(field)),
  })).filter(({ fields }) => fields.length > 0);

  function edit(key: string, value: boolean | string) {
    setDraft((current) => ({ ...current, [key]: value }));
    setStatus(undefined);
    if (refused?.key === key) setRefused(undefined);
  }

  function landed(next: HarnessView, text: string) {
    setShown(next);
    setDraft(draftOf(next.settings));
    setRefused(undefined);
    setStatus(text);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (changed === 0 || invalid || busy) return;
    setBusy(true);
    const outcome = await onSave(values);
    setBusy(false);
    if (outcome.ok) {
      const restart = Object.keys(values).some((key) =>
        outcome.value.atRestart.includes(key),
      );
      landed(
        outcome.value,
        restart
          ? "Saved. They apply from the next reply; those marked Restart when the backend restarts."
          : "Saved. They apply from the next reply.",
      );
    } else {
      setRefused({ key: refusedKey(outcome.problem), text: outcome.problem });
      setStatus(undefined);
    }
  }

  async function reset() {
    setConfirmingReset(false);
    setBusy(true);
    const outcome = await onReset();
    setBusy(false);
    if (outcome.ok)
      landed(outcome.value, "Every setting is back to the configuration.");
    else setRefused({ text: outcome.problem });
  }

  /* Two steps in one button: the first press arms it for 4 seconds, the second removes every saved value. */
  const resetButton = (
    <button
      type="button"
      disabled={shown.overridden.length === 0 || busy}
      onClick={() => (confirmingReset ? void reset() : setConfirmingReset(true))}
      onBlur={() => setConfirmingReset(false)}
      className={confirmingReset ? "hud-button hud-button-warn-solid" : "hud-button hud-button-warn"}
    >
      {confirmingReset ? "Reset? Confirm" : "Reset to defaults"}
    </button>
  );

  return (
    <article aria-labelledby="view-title-settings" className="page text-ink">
      {title}
      {phone}
      {/* Not a flex row: the (i) follows "Restart." and wraps with the sentence. */}
      <div className="settings-intro mb-6 text-sm text-muted">
        Changes apply from the next reply, except those marked <Restart />.{" "}
        <InfoNote
          label="Where saved values go"
          text="Saved values lie over config.toml and its environment overrides."
        />
      </div>
      {onRenameAssistant && (
        <section aria-label="Assistant" className="settings-section">
          <h3 className="hud-label m-0 mb-2 text-accent">Assistant</h3>
          <p className="m-0 mb-2 text-sm text-muted">
            Saved immediately. You can also ask the assistant in a Session.
          </p>
          <NameControl onRename={onRenameAssistant} />
        </section>
      )}
      {model && <ModelSection key="model" {...model} />}
      <Fragment key="updates">{updates}</Fragment>
      <form
        onSubmit={(event) => void save(event)}
        aria-label="Settings"
        aria-busy={busy || undefined}
        noValidate
      >
        {essentials.map(({ section, fields }) => (
          <fieldset key={section.id} className="settings-section">
            <legend className="hud-label mb-2 p-0 text-accent">
              {section.title}
            </legend>
            {section.hint && (
              <p className="m-0 mb-2 text-sm text-muted">{section.hint}</p>
            )}
            {rows(fields)}
          </fieldset>
        ))}
        {advanced.length > 0 && (
          <details
            open={advancedOpen}
            onToggle={(event) => setAdvancedOpen(event.currentTarget.open)}
            className="settings-disclosure"
          >
            <summary>
              <span>Advanced settings</span>
              {advancedChanged > 0 && (
                <span className="settings-disclosure-count">
                  · {advancedChanged} changed
                </span>
              )}
              {advancedProblems > 0 && (
                <span className="text-danger">· {advancedProblems} to fix</span>
              )}
            </summary>
            <p className="m-0 mb-4 text-sm text-muted">
              Budgets, limits and timings. The defaults suit most use.
            </p>
            {advanced.map(({ section, fields }) => (
              <fieldset key={section.id} className="settings-section">
                <legend className="settings-group-heading">
                  {section.title}
                </legend>
                {section.hint && !onTop.has(section.id) && (
                  <p className="m-0 mb-2 text-sm text-muted">{section.hint}</p>
                )}
                {rows(fields)}
              </fieldset>
            ))}
          </details>
        )}
        {refused && !refused.key && (
          <p role="alert" className="m-0 mb-2 break-words text-danger">
            {refused.text}
          </p>
        )}
        {/* The bar shows only while there is something to save or say; reset() sets busy before its status, so the live region is in place first. */}
        {!(dirty || busy || status) && <div className="mt-2">{resetButton}</div>}
        {(dirty || busy || status) && (
          <div className="settings-actions">
            {(dirty || busy) && (
              <button
                type="submit"
                disabled={changed === 0 || invalid || busy}
                className="hud-button hud-button-primary"
              >
                {busy && <span aria-hidden="true" className="progress-edge" />}
                {changed > 1 ? `Save ${changed} changes` : "Save"}
              </button>
            )}
            {dirty && (
              <button
                type="button"
                onClick={() => {
                  setDraft(draftOf(shown.settings));
                  setRefused(undefined);
                }}
                className="hud-button"
              >
                Discard changes
              </button>
            )}
            {changed > 0 && !busy && <span className="text-sm text-muted">Unsaved changes</span>}
            <span role="status" className="text-sm">
              {status && (
                <span key={status} className="status-ok">
                  {status}
                </span>
              )}
            </span>
            {/* Apart from Save, so the button that removes every saved value is not hit by mistake. */}
            <span className="ml-auto">{resetButton}</span>
          </div>
        )}
      </form>
      {modes && (
        <div className="mt-8">
          <ModesSection {...modes} />
        </div>
      )}
      {sync && <ExtensionSections {...sync} />}
      <details className="settings-disclosure mt-8">
        <summary>
          <span>Diagnostics</span>
          <span className="settings-disclosure-note">
            Configuration and secrets, read-only
          </span>
        </summary>
        <h3 className="settings-group-heading">Fixed by configuration</h3>
        <p className="m-0 mb-2 text-sm text-muted">
          Change these in config.toml or the environment, then restart the
          backend.
        </p>
        <dl aria-label="Fixed by configuration" className="settings-list">
          {shown.fixed.map((fixed) => (
            <div key={fixed.key} className="settings-list-row">
              <dt>{FIXED_LABELS[fixed.key] ?? fixed.key}</dt>
              <dd className="font-mono text-sm break-all">
                {fixed.value ?? <span className="text-muted">Not set</span>}
              </dd>
            </div>
          ))}
        </dl>
        <h3 className="settings-group-heading mt-6">Secrets</h3>
        <p className="m-0 mb-2 text-sm text-muted">
          Read from the environment, the Keychain or the Features page at start.
          The client only learns whether each is set.
        </p>
        <dl aria-label="Secrets" className="settings-list">
          {shown.secrets.map((secret) => (
            <div key={secret.source} className="settings-list-row">
              <dt>
                {secret.name}
                <span className="block font-mono text-xs text-muted">
                  {secret.source}
                </span>
              </dt>
              <dd className={secret.set ? "text-ink" : "text-muted"}>
                {secret.set ? (
                  <>
                    Set <span aria-hidden="true">••••••</span>
                  </>
                ) : (
                  "Not set"
                )}
              </dd>
            </div>
          ))}
        </dl>
      </details>
    </article>
  );
}

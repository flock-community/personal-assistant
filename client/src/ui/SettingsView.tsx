import { useEffect, useId, useState, type FormEvent } from "react";
import type { HarnessValues, HarnessView } from "../capture/port";
import type { Outcome } from "./EraseView";
import { NameControl } from "./NameControl";
import { SECTIONS, changes, draftOf, formatValue, refusedKey, type Draft, type Field } from "./settings";
import { RoundsLine, type RoundActions } from "./RoundsLine";
import { SyncSection, type SyncActions } from "./SyncSection";
import { VaultSection, type VaultActions } from "./VaultSection";
import { ModesSection, type ModeActions } from "./ModesSection";

const FIXED_LABELS: Record<string, string> = {
  "inference.engine": "Inference engine",
  "inference.base_url": "Model server",
  "inference.embedding_base_url": "Embedding server",
  "inference.model": "Model at start",
  "inference.embedding_model": "Embedding model",
  "notebook.path": "Notebook folder",
  "connectors.web_search.url": "Web search (SearXNG)",
};

/** A badge that says when a saved value takes effect. */
function Applies({ atRestart }: { atRestart: boolean }) {
  return (
    <span className={`settings-badge ${atRestart ? "settings-badge-restart" : ""}`}>{atRestart ? "Restart" : "Live"}</span>
  );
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
  const described = [field.hint ? hintId : "", problem ? problemId : ""].filter(Boolean).join(" ") || undefined;
  return (
    <div className="settings-row" data-key={field.key}>
      <div className="settings-label">
        <label htmlFor={id} className="text-ink">
          {field.label}
        </label>
        <Applies atRestart={atRestart} />
        {overridden && <span className="settings-badge settings-badge-changed">Changed</span>}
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
              inputMode={field.kind === "count" ? "numeric" : field.kind === "number" ? "decimal" : undefined}
              min={field.min}
              max={field.max}
              step={field.kind === "number" ? field.step : 1}
              value={typeof raw === "string" ? raw : ""}
              aria-invalid={problem ? true : undefined}
              aria-describedby={described}
              onChange={(event) => onChange(field.key, event.target.value)}
              className="hud-input min-w-0 flex-1 font-mono text-sm"
            />
            {field.unit && <span className="font-mono text-xs text-muted">{field.unit}</span>}
          </span>
        )}
      </div>
      <div className="settings-notes text-xs text-muted">
        {field.hint && <span id={hintId}>{field.hint} </span>}
        {overridden && (
          <span>
            Default {formatValue(fallback)}.{" "}
            <button
              type="button"
              onClick={() => onChange(field.key, field.kind === "switch" ? fallback === true : String(fallback ?? ""))}
              className="settings-link"
              aria-label={`Use the default for ${field.label}`}
            >
              Use default
            </button>
          </span>
        )}
        {pending && <span className="text-warn"> Saved; applies when the backend restarts.</span>}
        {problem && (
          <span id={problemId} role="alert" className="block text-danger">
            {problem}
          </span>
        )}
      </div>
    </div>
  );
}

/**
 * The settings page (ADR 0036): the Harness Settings by config.toml's sections, the configuration the client cannot
 * change, and whether each secret is set. A secret's value never reaches the client.
 */
export function SettingsView({
  view,
  loadError,
  onSave,
  onReset,
  onRenameAssistant,
  modes,
  vault,
  sync,
  rounds,
}: {
  view?: HarnessView;
  loadError?: string;
  onSave: (values: HarnessValues) => Promise<Outcome<HarnessView>>;
  onReset: () => Promise<Outcome<HarnessView>>;
  /** The assistant's name has its own route and store (ADR 0035); the page edits it there. */
  onRenameAssistant?: (name: string) => Promise<unknown>;
  /** The Modes have their own route and store (ADR 0043). */
  modes?: ModeActions;
  vault?: VaultActions;
  /** The task Extension and its Sync have their own routes (ADR 0045). */
  sync?: SyncActions;
  /** The last Round and its brief, read-only, under the Rounds settings (ADR 0040). */
  rounds?: RoundActions;
}) {
  const [shown, setShown] = useState<HarnessView | undefined>(view);
  const [draft, setDraft] = useState<Draft>(() => (view ? draftOf(view.settings) : {}));
  const [refused, setRefused] = useState<{ key?: string; text: string } | undefined>(undefined);
  const [status, setStatus] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [confirmingReset, setConfirmingReset] = useState(false);

  useEffect(() => {
    if (!view) return;
    setShown(view);
    setDraft(draftOf(view.settings));
  }, [view]);

  if (!shown) {
    return (
      <article aria-label="Settings" className="page hud-frame text-ink">
        <p aria-hidden="true" className="hud-label page-kicker">
          Settings <span className="text-accent">//</span> harness
        </p>
        <p role={loadError ? "alert" : "status"} className={`m-0 ${loadError ? "text-danger" : "text-muted"}`}>
          {loadError ?? "Loading settings."}
        </p>
      </article>
    );
  }

  const { values, problems } = changes(draft, shown.settings);
  const changed = Object.keys(values).length;
  const invalid = Object.keys(problems).length > 0;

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
      const restart = Object.keys(values).some((key) => outcome.value.atRestart.includes(key));
      landed(outcome.value, restart ? "Saved. Live settings apply from the next reply; the others when the backend restarts." : "Saved. They apply from the next reply.");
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
    if (outcome.ok) landed(outcome.value, "Every setting is back to the configuration.");
    else setRefused({ text: outcome.problem });
  }

  return (
    <article aria-label="Settings" className="page hud-frame text-ink">
      <p aria-hidden="true" className="hud-label page-kicker">
        Settings <span className="text-accent">//</span> harness
      </p>
      <p className="m-0 mb-4 text-sm text-muted">
        Saved values lie over config.toml and its environment overrides. <Applies atRestart={false} /> applies from the
        next reply; <Applies atRestart /> applies when the backend restarts.
      </p>
      {onRenameAssistant && (
        <section aria-label="Assistant" className="settings-section">
          <h2 className="page-heading">Assistant</h2>
          <p className="m-0 mb-2 text-sm text-muted">
            <Applies atRestart={false} /> Saved on its own, at once. You can also ask the assistant in a Session.
          </p>
          <NameControl onRename={onRenameAssistant} />
        </section>
      )}
      <form onSubmit={(event) => void save(event)} aria-label="Harness Settings" noValidate>
        {SECTIONS.map((section) => (
          <fieldset key={section.id} className="settings-section">
            <legend className="page-heading">{section.title}</legend>
            {section.hint && <p className="m-0 mb-2 text-sm text-muted">{section.hint}</p>}
            {section.id === "connectors" &&
              shown.unreachable.map((problem) => (
                <p key={problem} role="alert" className="m-0 mb-2 text-sm text-warn">
                  {problem}
                </p>
              ))}
            {section.fields
              .filter((field) => field.key in shown.settings && (!field.shownWhen || draft[field.shownWhen] === true))
              .map((field) => (
                <FieldRow
                  key={field.key}
                  field={field}
                  view={shown}
                  draft={draft}
                  problem={problems[field.key] ?? (refused?.key === field.key ? refused.text.slice(field.key.length + 2) : undefined)}
                  onChange={edit}
                />
              ))}
            {section.id === "rounds" && rounds && <RoundsLine {...rounds} />}
          </fieldset>
        ))}
        {refused && !refused.key && (
          <p role="alert" className="m-0 mb-2 break-words text-danger">
            {refused.text}
          </p>
        )}
        <div className="settings-actions">
          <button type="submit" disabled={changed === 0 || invalid || busy} className="hud-button hud-button-primary">
            {changed > 1 ? `Save ${changed} changes` : "Save"}
          </button>
          <button
            type="button"
            disabled={changed === 0 && !invalid}
            onClick={() => {
              setDraft(draftOf(shown.settings));
              setRefused(undefined);
            }}
            className="hud-button"
          >
            Discard changes
          </button>
          {confirmingReset ? (
            <span role="group" aria-label="Confirm reset" className="flex flex-wrap items-center gap-2">
              <span className="text-sm">Remove every saved value?</span>
              <button type="button" onClick={() => void reset()} className="hud-button hud-button-warn">
                Reset all
              </button>
              <button type="button" onClick={() => setConfirmingReset(false)} className="hud-button">
                Cancel
              </button>
            </span>
          ) : (
            <button
              type="button"
              disabled={shown.overridden.length === 0 || busy}
              onClick={() => setConfirmingReset(true)}
              className="hud-button hud-button-warn"
            >
              Reset to defaults
            </button>
          )}
          <span role="status" className="text-sm text-muted">
            {status}
          </span>
        </div>
      </form>
      {modes && (
        <div className="mt-8">
          <ModesSection {...modes} />
        </div>
      )}
      {vault && (
        <div className="mt-8">
          <VaultSection {...vault} />
        </div>
      )}
      {sync && (
        <div className="mt-8">
          <SyncSection {...sync} />
        </div>
      )}
      <h2 className="page-heading mt-8">Fixed by configuration</h2>
      <p className="m-0 mb-2 text-sm text-muted">Change these in config.toml or the environment, then restart the backend.</p>
      <dl aria-label="Fixed by configuration" className="settings-list">
        {shown.fixed.map((fixed) => (
          <div key={fixed.key} className="settings-list-row">
            <dt>{FIXED_LABELS[fixed.key] ?? fixed.key}</dt>
            <dd className="font-mono text-sm break-all">{fixed.value ?? <span className="text-muted">Not set</span>}</dd>
          </div>
        ))}
      </dl>
      <h2 className="page-heading mt-8">Secrets</h2>
      <p className="m-0 mb-2 text-sm text-muted">
        Read from the environment or the Keychain at start. The client only learns whether each is set.
      </p>
      <dl aria-label="Secrets" className="settings-list">
        {shown.secrets.map((secret) => (
          <div key={secret.source} className="settings-list-row">
            <dt>
              {secret.name}
              <span className="block font-mono text-xs text-muted">{secret.source}</span>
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
    </article>
  );
}

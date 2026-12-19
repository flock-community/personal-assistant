import { useEffect, useId, useState, type FormEvent } from "react";
import type { ModeCatalog, ModeInfo } from "../capture/port";
import {
  isChanged,
  MAX_PROMPT_CHARS,
  menuModes,
  moveMode,
  newMode,
  promptFits,
  promptLimit,
  refusedField,
  RESERVED_COMMANDS,
  resetMode,
} from "./modes";

export type ModesOutcome = { ok: true; value: ModeCatalog } | { ok: false; problem: string; code?: string };

export interface ModeActions {
  onLoad: () => Promise<ModesOutcome>;
  onSave: (catalog: ModeCatalog) => Promise<ModesOutcome>;
  /** The catalog the backend saved, so the composer menu follows at once. */
  onSaved?: (catalog: ModeCatalog) => void;
}

type Field = "name" | "symbol" | "description" | "command" | "prompt";

const FIELDS: readonly Field[] = ["name", "symbol", "description", "command", "prompt"];

const LIMITS = { name: 24, symbol: 2, description: 80, command: 20 } as const;

const FIELD_PROBLEMS: Record<string, string> = {
  id: "This Mode cannot be removed, only switched off.",
  name: "A name is 1 to 24 characters on one line, and no other Mode has it.",
  symbol: "A symbol is 1 or 2 characters, without spaces.",
  description: "A description is at most 80 characters on one line.",
  command: `A command is 1 to 20 lowercase letters, not ${RESERVED_COMMANDS.map((c) => `/${c}`).join(" or ")}, and no other Mode in the menu has it.`,
  sessionDefault: "New sessions must start in a Mode in the menu.",
  voiceNoteDefault: "Voice notes must start in a Mode in the menu.",
  modes: "Every built-in Mode stays; untick one instead.",
  retiredPrompt: "A prompt is 1 to 2000 characters.",
};

function promptProblem(catalog: ModeCatalog): string {
  const limit = promptLimit(catalog);
  return limit < 2000
    ? `A prompt is 1 to ${limit} characters: a longer one does not fit in the assistant's standing instructions.`
    : "A prompt is 1 to 2000 characters, and must fit in the assistant's standing instructions: shorten it.";
}

function fieldProblem(catalog: ModeCatalog, field: string): string | undefined {
  return field === "prompt" ? promptProblem(catalog) : FIELD_PROBLEMS[field];
}

/** What is wrong with a field before it is sent; the backend checks it again. */
function localProblem(catalog: ModeCatalog, index: number, field: Field): string | undefined {
  const mode = catalog.modes[index]!;
  const value = mode[field];
  if (field === "prompt") {
    if (mode.retired) return promptFits(value, MAX_PROMPT_CHARS) ? undefined : FIELD_PROBLEMS.retiredPrompt;
    return promptFits(value, promptLimit(catalog)) ? undefined : promptProblem(catalog);
  }
  if (field === "description") return value.length > LIMITS.description ? FIELD_PROBLEMS.description : undefined;
  if (value.trim() === "" || [...value.trim()].length > LIMITS[field]) return FIELD_PROBLEMS[field];
  if (field === "symbol" && /\s/.test(value.trim())) return FIELD_PROBLEMS.symbol;
  if (field === "name") {
    const clash = catalog.modes.some((other, at) => at !== index && other.name.trim().toLowerCase() === value.trim().toLowerCase());
    if (clash) return FIELD_PROBLEMS.name;
  }
  if (field === "command") {
    if (!/^[a-z]+$/.test(value) || RESERVED_COMMANDS.includes(value)) return FIELD_PROBLEMS.command;
    const clash = !mode.retired && catalog.modes.some((other, at) => at !== index && !other.retired && other.command === value);
    if (clash) return FIELD_PROBLEMS.command;
  }
  return undefined;
}

function label(mode: ModeInfo): string {
  return mode.name.trim() || "Untitled mode";
}

/** Each Mode that keeps Save off, by name with its first problem: its row may be closed or out of sight. */
export function blockingProblems(catalog: ModeCatalog): string[] {
  return catalog.modes.flatMap((mode, index) => {
    const problem = FIELDS.map((field) => localProblem(catalog, index, field)).find((found) => found !== undefined);
    return problem ? [`${label(mode)}: ${problem}`] : [];
  });
}

/**
 * The Modes on the settings page (ADR 0043): each Mode's name, symbol, command, description and prompt, the Modes the
 * user added, the retired ones, and the Mode a new Session and a Voice note start in. Saved apart from the Harness
 * Settings, every Mode at once; the prompt is the Stance from the next reply.
 */
export function ModesSection({ onLoad, onSave, onSaved }: ModeActions) {
  const id = useId();
  const [saved, setSaved] = useState<ModeCatalog | undefined>(undefined);
  const [draft, setDraft] = useState<ModeCatalog | undefined>(undefined);
  const [open, setOpen] = useState<string | undefined>(undefined);
  const [loadError, setLoadError] = useState<string | undefined>(undefined);
  const [refused, setRefused] = useState<{ index?: number; field: string; text: string } | undefined>(undefined);
  const [status, setStatus] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void onLoad().then((outcome) => {
      if (cancelled) return;
      if (outcome.ok) {
        setSaved(outcome.value);
        setDraft(outcome.value);
      } else setLoadError(outcome.problem);
    });
    return () => {
      cancelled = true;
    };
  }, [onLoad]);

  if (!draft || !saved) {
    return (
      <section aria-label="Modes" className="settings-section">
        <h3 className="hud-label m-0 mb-2 text-accent">Modes</h3>
        <p role={loadError ? "alert" : "status"} className={`m-0 text-sm ${loadError ? "text-danger" : "text-muted"}`}>
          {loadError ?? "Loading Modes."}
        </p>
      </section>
    );
  }

  const dirty = JSON.stringify(draft) !== JSON.stringify(saved);
  const problems = blockingProblems(draft);
  const usable = menuModes(draft);

  function change(next: ModeCatalog) {
    setDraft(next);
    setStatus(undefined);
    setRefused(undefined);
  }

  function edit(index: number, patch: Partial<ModeInfo>) {
    change({ ...draft!, modes: draft!.modes.map((mode, at) => (at === index ? { ...mode, ...patch } : mode)) });
  }

  function add() {
    const mode = newMode(draft!);
    change({ ...draft!, modes: [...draft!.modes, mode] });
    setOpen(mode.id);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!dirty || problems.length > 0 || busy) return;
    setBusy(true);
    const outcome = await onSave(draft!);
    setBusy(false);
    if (outcome.ok) {
      setSaved(outcome.value);
      setDraft(outcome.value);
      setRefused(undefined);
      setStatus("Saved. The Modes apply from the next reply.");
      onSaved?.(outcome.value);
    } else {
      const at = outcome.code === "invalid-fields" ? refusedField(outcome.problem) : undefined;
      const text = at ? (fieldProblem(draft!, at.field) ?? outcome.problem) : outcome.problem;
      setRefused({ index: at?.index, field: at?.field ?? "", text });
      if (at?.index !== undefined) setOpen(draft!.modes[at.index]?.id);
      setStatus(undefined);
    }
  }

  return (
    <form aria-label="Modes" aria-busy={busy || undefined} onSubmit={(event) => void save(event)} noValidate className="settings-section">
      <h3 className="hud-label m-0 mb-2 text-accent">Modes</h3>
      <p className="m-0 mb-3 text-sm text-muted">
        How the assistant answers. A Mode&apos;s prompt is how it behaves while a Session is in that Mode, in place
        of the Sparring one. Changes apply from the next reply. Tick a Mode to put it in the menu. A Mode is never
        deleted, because messages name it: untick it to take it out of the menu.
      </p>
      <div className="settings-row">
        <div className="settings-label">
          <label htmlFor={`${id}-session`} className="text-ink">
            New sessions start in
          </label>
        </div>
        <div className="settings-control">
          <select
            id={`${id}-session`}
            value={draft.sessionDefault}
            onChange={(event) => change({ ...draft, sessionDefault: event.target.value })}
            className="hud-input text-sm"
          >
            {usable.map((mode) => (
              <option key={mode.id} value={mode.id}>
                {mode.symbol} {mode.name}
              </option>
            ))}
          </select>
        </div>
        <div className="settings-notes text-xs text-muted">
          {refused?.field === "sessionDefault" && (
            <span role="alert" className="block text-danger">
              {refused.text}
            </span>
          )}
        </div>
      </div>
      <div className="settings-row">
        <div className="settings-label">
          <label htmlFor={`${id}-voice`} className="text-ink">
            Voice notes start in
          </label>
        </div>
        <div className="settings-control">
          <select
            id={`${id}-voice`}
            value={draft.voiceNoteDefault}
            onChange={(event) => change({ ...draft, voiceNoteDefault: event.target.value })}
            className="hud-input text-sm"
          >
            {usable.map((mode) => (
              <option key={mode.id} value={mode.id}>
                {mode.symbol} {mode.name}
              </option>
            ))}
          </select>
        </div>
        <div className="settings-notes text-xs text-muted">
          The Session of a voice note from the phone.
          {refused?.field === "voiceNoteDefault" && (
            <span role="alert" className="block text-danger">
              {refused.text}
            </span>
          )}
        </div>
      </div>

      <ul aria-label="Modes" className="mode-list m-0 mt-3 list-none p-0">
        {draft.modes.map((mode, index) => (
          <ModeRow
            key={mode.id}
            mode={mode}
            index={index}
            count={draft.modes.length}
            promptLimit={promptLimit(draft)}
            open={open === mode.id}
            isDefault={mode.id === draft.sessionDefault || mode.id === draft.voiceNoteDefault}
            problem={(field) =>
              localProblem(draft, index, field) ?? (refused?.index === index && refused.field === field ? refused.text : undefined)
            }
            refusedHere={refused?.index === index && refused.field === "id" ? refused.text : undefined}
            onToggle={() => setOpen((current) => (current === mode.id ? undefined : mode.id))}
            onEdit={(patch) => edit(index, patch)}
            onMove={(step) => change(moveMode(draft, index, step))}
            onReset={() => edit(index, resetMode(mode))}
          />
        ))}
      </ul>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button type="button" onClick={add} disabled={draft.modes.length >= 24} className="hud-button">
          Add mode
        </button>
        <button type="submit" disabled={!dirty || problems.length > 0 || busy} className="hud-button hud-button-primary">
          {busy && <span aria-hidden="true" className="progress-edge" />}
          Save modes
        </button>
        <button type="button" disabled={!dirty || busy} onClick={() => change(saved)} className="hud-button">
          Discard changes
        </button>
        <span role="status" className="text-sm">
          {status && (
            <span key={status} className="status-ok">
              {status}
            </span>
          )}
        </span>
        {refused && !["sessionDefault", "voiceNoteDefault"].includes(refused.field) && (
          <span role="alert" className="text-sm text-danger">
            {refused.index === undefined ? refused.text : `Not saved. ${label(draft.modes[refused.index]!)}: ${refused.text}`}
          </span>
        )}
        {dirty && problems.length > 0 && (
          <span role="alert" className="basis-full text-sm text-danger">
            {problems.map((problem) => (
              <span key={problem} className="block">
                {problem}
              </span>
            ))}
          </span>
        )}
      </div>
    </form>
  );
}

function ModeRow({
  mode,
  index,
  count,
  promptLimit,
  open,
  isDefault,
  problem,
  refusedHere,
  onToggle,
  onEdit,
  onMove,
  onReset,
}: {
  mode: ModeInfo;
  index: number;
  count: number;
  promptLimit: number;
  open: boolean;
  isDefault: boolean;
  problem: (field: Field) => string | undefined;
  refusedHere?: string;
  onToggle: () => void;
  onEdit: (patch: Partial<ModeInfo>) => void;
  onMove: (step: number) => void;
  onReset: () => void;
}) {
  const id = useId();
  const bodyId = `${id}-body`;
  const name = label(mode);
  const anyProblem = FIELDS.some((field) => problem(field));
  return (
    <li className="mode-row" data-retired={mode.retired || undefined} data-mode-id={mode.id}>
      <div className="mode-row-head">
        <input
          type="checkbox"
          aria-label={`${name} in the menu`}
          title={!mode.retired && isDefault ? "A default Mode stays in the menu: pick another default first." : undefined}
          checked={!mode.retired}
          disabled={!mode.retired && isDefault}
          onChange={(event) => onEdit({ retired: !event.target.checked })}
          className="mode-row-switch"
        />
        <button type="button" aria-expanded={open} aria-controls={bodyId} onClick={onToggle} className="mode-row-toggle">
          <span aria-hidden="true" className="mode-option-symbol">
            {mode.symbol}
          </span>
          <span className="flex min-w-0 flex-1 flex-col text-left">
            <span className="text-ink">
              {name} <span className="font-mono text-xs text-muted">/{mode.command}</span>
            </span>
            <span className="mode-option-blurb">{mode.description}</span>
          </span>
          {!mode.builtIn && <span className="settings-badge">Added</span>}
          {isChanged(mode) && <span className="settings-badge settings-badge-changed">Changed</span>}
          {mode.retired && <span className="settings-badge">Off</span>}
          {anyProblem && <span className="settings-badge settings-badge-restart">Check</span>}
        </button>
        <span className="flex flex-none gap-1">
          <button type="button" aria-label={`Move ${name} up`} disabled={index === 0} onClick={() => onMove(-1)} className="hud-button mode-row-move">
            ↑
          </button>
          <button type="button" aria-label={`Move ${name} down`} disabled={index === count - 1} onClick={() => onMove(1)} className="hud-button mode-row-move">
            ↓
          </button>
        </span>
      </div>
      {open && (
        <div id={bodyId} role="group" aria-label={`${name} settings`} className="mode-row-body">
          <ModeField label="Name" field="name" value={mode.name} problem={problem("name")} onChange={(name) => onEdit({ name })} />
          <ModeField label="Symbol" field="symbol" value={mode.symbol} problem={problem("symbol")} onChange={(symbol) => onEdit({ symbol })} narrow />
          <ModeField
            label="Command"
            field="command"
            value={mode.command}
            prefix="/"
            problem={problem("command")}
            onChange={(command) => onEdit({ command: command.toLowerCase() })}
            narrow
          />
          <ModeField
            label="Description"
            field="description"
            value={mode.description}
            hint="Shown in the Mode menu."
            problem={problem("description")}
            onChange={(description) => onEdit({ description })}
          />
          <ModeField
            label="Prompt"
            field="prompt"
            value={mode.prompt}
            multiline
            hint={`How the assistant behaves in this Mode. ${mode.prompt.trim().length}/${promptLimit} characters.`}
            problem={problem("prompt")}
            onChange={(prompt) => onEdit({ prompt })}
          />
          <div className="flex flex-wrap items-center gap-2 pt-1">
            {mode.builtIn && (
              <button type="button" disabled={!isChanged(mode)} onClick={onReset} className="hud-button">
                Reset to default
              </button>
            )}
            {!mode.retired && isDefault && (
              <span className="text-xs text-muted">A default Mode stays in the menu: pick another default first.</span>
            )}
            {refusedHere && (
              <span role="alert" className="text-xs text-danger">
                {refusedHere}
              </span>
            )}
          </div>
        </div>
      )}
    </li>
  );
}

function ModeField({
  label,
  field,
  value,
  hint,
  problem,
  prefix,
  multiline = false,
  narrow = false,
  onChange,
}: {
  label: string;
  field: Field;
  value: string;
  hint?: string;
  problem?: string;
  prefix?: string;
  multiline?: boolean;
  narrow?: boolean;
  onChange: (value: string) => void;
}) {
  const id = useId();
  const notesId = `${id}-notes`;
  const common = {
    id,
    value,
    "aria-invalid": problem ? true : undefined,
    "aria-describedby": hint || problem ? notesId : undefined,
    "data-field": field,
  };
  return (
    <div className="settings-row">
      <div className="settings-label">
        <label htmlFor={id} className="text-ink">
          {label}
        </label>
      </div>
      <div className="settings-control">
        {multiline ? (
          <textarea {...common} rows={5} onChange={(event) => onChange(event.target.value)} className="hud-input mode-prompt min-w-0 flex-1 text-sm" />
        ) : (
          <span className={`flex items-center gap-1 ${narrow ? "" : "min-w-0 flex-1"}`}>
            {prefix && <span className="font-mono text-sm text-muted">{prefix}</span>}
            <input
              {...common}
              type="text"
              onChange={(event) => onChange(event.target.value)}
              className={`hud-input text-sm ${narrow ? "w-32 font-mono" : "min-w-0 flex-1"}`}
            />
          </span>
        )}
      </div>
      <div id={notesId} className="settings-notes text-xs text-muted">
        {hint}
        {problem && (
          <span role="alert" className="block text-danger">
            {problem}
          </span>
        )}
      </div>
    </div>
  );
}

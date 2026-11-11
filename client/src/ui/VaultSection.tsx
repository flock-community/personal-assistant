import { useEffect, useId, useState, type FormEvent, type ReactNode } from "react";
import type { VaultView } from "../capture/port";

export type VaultOutcome = { ok: true; value: VaultView } | { ok: false; problem: string; code?: string };

export interface VaultActions {
  onLoad: () => Promise<VaultOutcome>;
  onChoose: (path: string, writableFolder?: string) => Promise<VaultOutcome>;
  onForget: () => Promise<VaultOutcome>;
}

const DEFAULT_FOLDER = "Assistant";

const SOURCE_LABELS: Record<VaultView["source"], string> = {
  SAVED: "Chosen here",
  CONFIGURATION: "From the configuration",
  NONE: "Not set",
};

interface Draft {
  path: string;
  writableFolder: string;
}

function draftOf(view: VaultView): Draft {
  return { path: view.path ?? "", writableFolder: view.writableFolder };
}

/** Which input a Problem of PUT /vault belongs to, by its code. */
function fieldOf(code?: string): keyof Draft | undefined {
  if (code === "vault-not-a-folder") return "path";
  if (code === "vault-writable-folder") return "writableFolder";
  return undefined;
}

function Row({
  label,
  htmlFor,
  control,
  notes,
}: {
  label: ReactNode;
  htmlFor?: string;
  control: ReactNode;
  notes?: ReactNode;
}) {
  return (
    <div className="settings-row">
      <div className="settings-label">
        {htmlFor ? (
          <label htmlFor={htmlFor} className="text-ink">
            {label}
          </label>
        ) : (
          <span className="text-ink">{label}</span>
        )}
      </div>
      <div className="settings-control">{control}</div>
      <div className="settings-notes text-xs text-muted">{notes}</div>
    </div>
  );
}

/**
 * The Vault on the settings page (ADR 0037): the user's own folder of notes. Saved apart from the Harness Settings,
 * because the backend checks the folder exists; a choice saved here takes the place of the configured one until the
 * user forgets it.
 */
export function VaultSection({ onLoad, onChoose, onForget, initial }: VaultActions & { initial?: VaultView }) {
  const id = useId();
  const pathId = `${id}-path`;
  const folderId = `${id}-folder`;
  const [view, setView] = useState<VaultView | undefined>(initial);
  const [draft, setDraft] = useState<Draft>(() => (initial ? draftOf(initial) : { path: "", writableFolder: DEFAULT_FOLDER }));
  const [loadError, setLoadError] = useState<string | undefined>(undefined);
  const [refused, setRefused] = useState<{ field?: keyof Draft; text: string } | undefined>(undefined);
  const [status, setStatus] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (initial) return;
    let current = true;
    void onLoad().then((outcome) => {
      if (!current) return;
      if (outcome.ok) {
        setView(outcome.value);
        setDraft(draftOf(outcome.value));
      } else setLoadError(outcome.problem);
    });
    return () => {
      current = false;
    };
  }, [initial, onLoad]);

  if (!view) {
    return (
      <section aria-label="Vault" className="settings-section">
        <h2 className="page-heading">Vault</h2>
        <p role={loadError ? "alert" : undefined} className={`m-0 text-sm ${loadError ? "text-danger" : "text-muted"}`}>
          {loadError ?? "Loading the Vault."}
        </p>
      </section>
    );
  }

  const changed = draft.path.trim() !== (view.path ?? "") || draft.writableFolder.trim() !== view.writableFolder;

  function edit(field: keyof Draft, value: string) {
    setDraft((current) => ({ ...current, [field]: value }));
    setStatus(undefined);
    if (refused?.field === field) setRefused(undefined);
  }

  async function run(work: () => Promise<VaultOutcome>, done: (next: VaultView) => string) {
    setBusy(true);
    const outcome = await work();
    setBusy(false);
    if (outcome.ok) {
      setView(outcome.value);
      setDraft(draftOf(outcome.value));
      setRefused(undefined);
      setStatus(done(outcome.value));
    } else {
      setRefused({ field: fieldOf(outcome.code), text: outcome.problem });
      setStatus(undefined);
    }
  }

  function save(event: FormEvent) {
    event.preventDefault();
    if (!changed || busy) return;
    const path = draft.path.trim();
    const folder = draft.writableFolder.trim();
    void run(
      () => onChoose(path, folder === "" ? undefined : folder),
      (next) => (next.path ? "Saved. The assistant reads it from the next reply." : "Saved. The Vault is off."),
    );
  }

  function forget() {
    if (busy) return;
    void run(onForget, (next) =>
      next.source === "CONFIGURATION" ? "Forgotten. The configured Vault applies again." : "Forgotten. No Vault is configured.",
    );
  }

  const problem = (field: keyof Draft) =>
    refused?.field === field ? (
      <span id={`${id}-${field}-problem`} role="alert" className="block text-danger">
        {refused.text}
      </span>
    ) : undefined;
  const describedBy = (field: keyof Draft, hint: string) =>
    [hint, refused?.field === field ? `${id}-${field}-problem` : ""].filter(Boolean).join(" ");

  return (
    <form onSubmit={save} aria-label="Vault" noValidate>
      <fieldset className="settings-section">
        <legend className="page-heading">Vault</legend>
        <p className="m-0 mb-2 text-sm text-muted">
          Your own folder of notes, such as an Obsidian vault. The assistant reads it on this machine and writes new notes
          only in the writable folder, after you approve each one. Saved here, it takes the place of vault.path in
          config.toml.
        </p>
        <Row
          label="In use"
          control={
            <span className="flex flex-wrap items-center justify-end gap-2" data-testid="vault-state">
              <span className="settings-badge settings-badge-changed">{SOURCE_LABELS[view.source]}</span>
              {view.path ? (
                <span className={`settings-badge ${view.available ? "" : "settings-badge-restart"}`}>
                  {view.available ? "Found" : "Not found"}
                </span>
              ) : (
                <span className="settings-badge settings-badge-changed">Off</span>
              )}
            </span>
          }
          notes={
            view.path && !view.available ? (
              <span className="text-warn">The folder does not exist now, so the assistant does not use it.</span>
            ) : undefined
          }
        />
        <Row
          label="Folder"
          htmlFor={pathId}
          control={
            <input
              id={pathId}
              type="text"
              value={draft.path}
              placeholder="Off"
              spellCheck={false}
              autoComplete="off"
              aria-invalid={refused?.field === "path" ? true : undefined}
              aria-describedby={describedBy("path", `${pathId}-hint`)}
              onChange={(event) => edit("path", event.target.value)}
              className="hud-input min-w-0 flex-1 font-mono text-sm"
            />
          }
          notes={
            <>
              <span id={`${pathId}-hint`}>An absolute path, or one that starts with ~. Save it empty to turn the Vault off. </span>
              {problem("path")}
            </>
          }
        />
        <Row
          label="Writable folder"
          htmlFor={folderId}
          control={
            <input
              id={folderId}
              type="text"
              value={draft.writableFolder}
              placeholder={DEFAULT_FOLDER}
              spellCheck={false}
              autoComplete="off"
              aria-invalid={refused?.field === "writableFolder" ? true : undefined}
              aria-describedby={describedBy("writableFolder", `${folderId}-hint`)}
              onChange={(event) => edit("writableFolder", event.target.value)}
              className="hud-input min-w-0 flex-1 font-mono text-sm"
            />
          }
          notes={
            <>
              <span id={`${folderId}-hint`}>Inside the Vault. The assistant writes new notes here and nowhere else. </span>
              {problem("writableFolder")}
            </>
          }
        />
        {refused && !refused.field && (
          <p role="alert" className="m-0 my-2 break-words text-danger">
            {refused.text}
          </p>
        )}
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <button type="submit" disabled={!changed || busy} className="hud-button hud-button-primary">
            Save Vault
          </button>
          <button
            type="button"
            disabled={view.source !== "SAVED" || busy}
            onClick={forget}
            className="hud-button hud-button-warn"
          >
            Forget Vault
          </button>
          <span aria-live="polite" className="text-sm text-muted">
            {status}
          </span>
        </div>
      </fieldset>
    </form>
  );
}

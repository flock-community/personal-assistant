import { useCallback, useEffect, useId, useState } from "react";
import type { HarnessValues, TranscriptionView } from "../capture/port";
import { changing, installLabel, installLine, serverLine, size } from "./transcription";

export type TranscriptionOutcome = { ok: true; value: TranscriptionView } | { ok: false; problem: string };

export interface TranscriptionActions {
  onLoad: () => Promise<TranscriptionOutcome>;
  /** Saves Harness Settings of transcription, then reads the view again. */
  onSave: (values: HarnessValues) => Promise<TranscriptionOutcome>;
  onInstall: () => Promise<TranscriptionOutcome>;
  onRemove: (name: string) => Promise<TranscriptionOutcome>;
}

/** How often the section reads the view while the install runs or the server loads. */
const POLL_MS = 1000;

/**
 * Transcription on the settings page (ADR 0052): whether the laptop transcribes the phone's voice notes with Whisper,
 * with which model, and the install of the program and the model. The switch and the model are Harness Settings and
 * save at once. The server starts when there is speech to transcribe and stops when idle, so its memory goes back to the chat
 * model. `revision` changes when the page saved or reset the Harness Settings: the section reads the view again.
 */
export function TranscriptionSection({
  onLoad,
  onSave,
  onInstall,
  onRemove,
  revision,
  initial,
}: TranscriptionActions & { revision?: unknown; initial?: TranscriptionView }) {
  const switchId = useId();
  const [view, setView] = useState<TranscriptionView | undefined>(initial);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [busy, setBusy] = useState(false);

  const landed = useCallback((outcome: TranscriptionOutcome) => {
    if (outcome.ok) {
      setView(outcome.value);
      setProblem(undefined);
    } else setProblem(outcome.problem);
  }, []);

  useEffect(() => {
    let current = true;
    void onLoad().then((outcome) => current && landed(outcome));
    return () => {
      current = false;
    };
  }, [onLoad, landed, revision]);

  useEffect(() => {
    if (!view || !changing(view)) return;
    const timer = setTimeout(() => void onLoad().then(landed), POLL_MS);
    return () => clearTimeout(timer);
  }, [view, onLoad, landed]);

  async function run(work: () => Promise<TranscriptionOutcome>) {
    setBusy(true);
    landed(await work());
    setBusy(false);
  }

  if (!view) {
    return (
      <section aria-label="Transcription" className="settings-section">
        <h2 className="page-heading">Transcription</h2>
        <p role={problem ? "alert" : undefined} className={`m-0 text-sm ${problem ? "text-danger" : "text-muted"}`}>
          {problem ?? "Loading the transcription."}
        </p>
      </section>
    );
  }

  const unconfigured = view.server === "unconfigured";
  const installing = view.install.state === "program" || view.install.state === "model";
  const install = installLabel(view);
  const progress = installLine(view);
  const cannotInstall = view.program === undefined && view.installer === undefined;

  return (
    <section aria-label="Transcription" className="settings-section">
      <h2 className="page-heading">Transcription</h2>
      <p className="m-0 mb-2 text-sm text-muted">
        Whisper on the laptop turns speech into text: what you say into the microphone of the message box, and the
        voice notes from the phone. It starts when there is speech to transcribe and stops when there was none for a
        while, so its memory goes back to the chat model. Saved at once.
      </p>

      {!unconfigured && (
        <div className="settings-row">
          <div className="settings-label">
            <label htmlFor={switchId} className="text-ink">
              Transcribe speech on the laptop
            </label>
          </div>
          <div className="settings-control">
            <input
              id={switchId}
              type="checkbox"
              role="switch"
              checked={view.enabled}
              aria-checked={view.enabled}
              disabled={busy}
              onChange={(event) => void run(() => onSave({ "transcription.enabled": event.target.checked }))}
              className="settings-switch"
            />
          </div>
          <div className="settings-notes text-xs text-muted">
            Off: the message box has no microphone, and voice notes wait on the phone or the phone transcribes them
            itself.
          </div>
        </div>
      )}

      <p role="status" className="m-0 py-2 text-sm">
        {serverLine(view)}
      </p>

      {!unconfigured && (
        <>
          <div role="group" aria-label="Whisper model" className="py-2">
            <p className="hud-label m-0 mb-1">Model</p>
            {view.models.map((model) => (
              <div key={model.name} className="flex flex-wrap items-start gap-2 py-1">
                <button
                  type="button"
                  aria-pressed={model.name === view.model}
                  disabled={busy}
                  onClick={() => model.name !== view.model && void run(() => onSave({ "transcription.model": model.name }))}
                  className="hud-option min-w-0 flex-1 text-left"
                >
                  <span aria-hidden="true" className="option-pip" />
                  <span className="min-w-0">
                    <span className="block">
                      {model.label} <span className="font-mono text-xs text-muted">{size(model.bytes)}</span>
                    </span>
                    <span className="block text-xs text-muted">
                      {model.note} {model.installed ? "On the laptop." : "Not downloaded."}
                    </span>
                  </span>
                </button>
                {model.installed && (
                  <button
                    type="button"
                    disabled={busy || installing}
                    onClick={() => void run(() => onRemove(model.name))}
                    className="hud-button flex-none"
                    aria-label={`Remove ${model.label} from the laptop`}
                  >
                    Remove
                  </button>
                )}
              </div>
            ))}
          </div>

          <p className="m-0 py-1 text-sm text-muted">
            {view.program ? (
              <>
                whisper-server: <span className="font-mono break-all">{view.program}</span>
              </>
            ) : view.installer ? (
              `whisper-server is not installed. Install gets it with ${view.installer}.`
            ) : (
              "whisper-server is not installed, and the laptop cannot install it here. Install whisper.cpp yourself."
            )}
          </p>

          {progress && (
            <p role="status" className="m-0 py-1 text-sm text-pending">
              {progress}
            </p>
          )}
          {view.install.state === "failed" && (
            <p role="alert" className="m-0 py-1 text-sm break-words text-danger">
              The last install stopped: {view.install.problem}
            </p>
          )}
          {install && (
            <div className="settings-actions">
              <button
                type="button"
                disabled={busy || installing || cannotInstall}
                onClick={() => void run(onInstall)}
                className="hud-button hud-button-primary"
              >
                {install}
              </button>
              <span className="text-xs text-muted">
                {view.program ? "" : `Uses ${view.installer ?? "the installer"}. `}
                The model comes from Hugging Face; the backend checks the file before it keeps it.
              </span>
            </div>
          )}
        </>
      )}

      {problem && (
        <p role="alert" className="m-0 mt-2 break-words text-danger">
          {problem}
        </p>
      )}
    </section>
  );
}

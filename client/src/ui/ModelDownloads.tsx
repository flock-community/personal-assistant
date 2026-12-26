import { useEffect, useState } from "react";
import type { DownloadableModels, ModelList } from "../capture/port";
import { downloadLine, downloading, modelProblem } from "./models";

const PROGRESS_READ_MS = 1000;

/** The chat models the user can download from Hugging Face (ADR 0092). Shows nothing without a catalog. */
export function ModelDownloads({
  served,
  onList,
  onDownload,
}: {
  served?: ModelList;
  onList: () => Promise<DownloadableModels>;
  onDownload: (name: string) => Promise<DownloadableModels>;
}) {
  const [list, setList] = useState<DownloadableModels | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const busy = downloading(list);

  useEffect(() => {
    let gone = false;
    // A read that fails keeps what is shown: the next one, or the next visit, repairs it.
    const read = () => onList().then((next) => !gone && setList(next)).catch(() => undefined);
    if (!busy) {
      void read();
      return () => void (gone = true);
    }
    const handle = setInterval(() => {
      if (document.visibilityState === "visible") void read();
    }, PROGRESS_READ_MS);
    return () => {
      gone = true;
      clearInterval(handle);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [busy]);

  if (!list || list.models.length === 0) return null;

  async function start(name: string) {
    setProblem(undefined);
    try {
      setList(await onDownload(name));
    } catch (error) {
      setProblem(modelProblem(error));
    }
  }

  const failed = list.download?.problem;
  return (
    <div role="group" aria-label="Downloads" className="mt-4">
      <p className="m-0 mb-2 text-sm text-muted">Download from Hugging Face. Restart the model server to use a new model.</p>
      <details className="mb-2 text-sm text-muted">
        <summary className="cursor-pointer text-ink">Which model fits?</summary>
        <p className="m-0 mt-2">
          Mac: up to about three quarters of the memory, minus a few GB. Linux: graphics card first; the rest in normal
          memory is slower.
        </p>
      </details>
      {list.models.map((model) => {
        const offered = model.onDisk === "ABSENT" || model.onDisk === "PARTIAL";
        const running = busy && list.download?.model === model.name;
        return (
          <div key={model.name} className="settings-row">
            <div className="settings-label block min-w-0">
              <span className="break-words text-ink">{model.name}</span>
              <p className="m-0 text-sm text-muted">
                {model.note} · Recommended: {model.fits}
              </p>
              <p role={running ? "status" : undefined} className={`m-0 text-xs ${running ? "text-pending" : "text-muted"}`}>
                {downloadLine(model, list, served)}
              </p>
            </div>
            {offered && !running && (
              <div className="settings-control">
                <button
                  type="button"
                  className="hud-button"
                  disabled={busy}
                  aria-label={`${model.onDisk === "PARTIAL" ? "Resume" : "Download"} ${model.name}`}
                  onClick={() => void start(model.name)}
                >
                  {model.onDisk === "PARTIAL" ? "Resume" : "Download"}
                </button>
              </div>
            )}
          </div>
        );
      })}
      <p className="m-0 mt-2 text-sm text-muted">
        Another model? Put its folder in <code>~/models</code> and restart the model server.
      </p>
      {(problem ?? failed) && (
        <p role="alert" className="m-0 mt-2 text-sm break-words text-danger">
          {problem ?? `The download of ${list.download?.model} stopped: ${failed}.`}
        </p>
      )}
    </div>
  );
}

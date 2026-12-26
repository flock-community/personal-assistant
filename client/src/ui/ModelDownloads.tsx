import { useEffect, useState } from "react";
import type { DownloadableModels, ModelList } from "../capture/port";
import { downloadLine, downloading, modelProblem } from "./models";

const PROGRESS_READ_MS = 1000;

/** The optional login at Hugging Face: `hf` gives a code, and the user enters it in the browser. */
function HubLogin({
  login,
  asking,
  onLogin,
}: {
  login: DownloadableModels["login"];
  asking: boolean;
  onLogin: () => void;
}) {
  if (login.state === "LOGGED_IN") return <p className="m-0 mb-2 text-sm text-muted">Logged in to Hugging Face.</p>;
  if (login.state === "WAITING") {
    return (
      <div role="status" className="mb-2 flex flex-wrap items-center gap-3 text-sm text-muted">
        <span>
          Your code: <strong className="font-mono text-ink">{login.code}</strong>
        </span>
        <a href={login.url} target="_blank" rel="noopener noreferrer" className="hud-button hud-button-primary">
          Enter it at Hugging Face
        </a>
      </div>
    );
  }
  return (
    <div className="mb-2 flex flex-wrap items-center gap-3 text-sm text-muted">
      <button type="button" className="hud-button" disabled={asking} onClick={onLogin}>
        Log in to Hugging Face
      </button>
      <span>Optional, for faster downloads.</span>
      {login.problem && (
        <p role="alert" className="m-0 basis-full text-danger">
          {login.problem}.
        </p>
      )}
    </div>
  );
}

/** The chat models the user can download from Hugging Face (ADR 0092). Shows nothing without a catalog. */
export function ModelDownloads({
  served,
  onList,
  onDownload,
  onLogin,
}: {
  served?: ModelList;
  onList: () => Promise<DownloadableModels>;
  onDownload: (name: string) => Promise<DownloadableModels>;
  onLogin: () => Promise<DownloadableModels>;
}) {
  const [list, setList] = useState<DownloadableModels | undefined>(undefined);
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const [askingLogin, setAskingLogin] = useState(false);
  const busy = downloading(list);
  const changing = busy || list?.login.state === "WAITING";

  useEffect(() => {
    let gone = false;
    // A read that fails keeps what is shown: the next one, or the next visit, repairs it.
    const read = () => onList().then((next) => !gone && setList(next)).catch(() => undefined);
    if (!changing) {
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
  }, [changing]);

  if (!list || list.models.length === 0) return null;

  async function run(call: () => Promise<DownloadableModels>) {
    setProblem(undefined);
    try {
      setList(await call());
    } catch (error) {
      setProblem(modelProblem(error));
    }
  }

  async function logIn() {
    setAskingLogin(true);
    await run(onLogin);
    setAskingLogin(false);
  }

  const failed = list.download?.problem;
  return (
    <div role="group" aria-label="Downloads" className="mt-4">
      <p className="m-0 mb-2 text-sm text-muted">
        Download from Hugging Face, or put your own model&apos;s folder in <code>~/models</code>. Restart the model server to
        use a new model.
      </p>
      <HubLogin login={list.login} asking={askingLogin} onLogin={() => void logIn()} />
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
                  onClick={() => void run(() => onDownload(model.name))}
                >
                  {model.onDisk === "PARTIAL" ? "Resume" : "Download"}
                </button>
              </div>
            )}
          </div>
        );
      })}
      {(problem ?? failed) && (
        <p role="alert" className="m-0 mt-2 text-sm break-words text-danger">
          {problem ?? `The download of ${list.download?.model} stopped: ${failed}.`}
        </p>
      )}
    </div>
  );
}

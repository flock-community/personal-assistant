import { useId, useState, useSyncExternalStore } from "react";
import { chooseChannel, desktop, type UpdateChannel } from "./desktop";

const CHANNELS: { channel: UpdateChannel; label: string; hint: string }[] = [
  { channel: "stable", label: "Stable", hint: "The newest release." },
  { channel: "latest", label: "Latest", hint: "Newest changes, before they're released. May break." },
];

/**
 * Which versions Update moves to (ADR 0091), and the version that runs. The app that runs the stack keeps the choice,
 * so it saves at once and shows while the backend is unreachable. Hidden when no such app answers.
 */
export function UpdatesSection() {
  const state = useSyncExternalStore(desktop.subscribe, desktop.state, desktop.state);
  const [choosing, setChoosing] = useState(false);
  const [failed, setFailed] = useState(false);
  const id = useId();

  if (!state?.channel) return null;
  const { channel, version, updateAvailable } = state;
  const waits = channel === "stable" && version?.released === false && !updateAvailable;

  async function choose(next: UpdateChannel) {
    if (choosing || next === channel) return;
    setChoosing(true);
    setFailed(false);
    setFailed(!(await chooseChannel(next)));
    setChoosing(false);
  }

  return (
    <section aria-label="Updates" className="settings-section">
      <h3 className="hud-label m-0 mb-2 text-accent">Updates</h3>
      <p className="m-0 mb-2 text-sm text-muted">What Update installs. Saved immediately.</p>
      <div role="group" aria-label="Update channel">
        {CHANNELS.map(({ channel: option, label, hint }) => (
          <button
            key={option}
            type="button"
            aria-pressed={option === channel}
            aria-disabled={choosing}
            aria-labelledby={`${id}-${option}`}
            aria-describedby={`${id}-${option}-hint`}
            onClick={() => void choose(option)}
            className="hud-option"
          >
            <span aria-hidden="true" className="option-pip" />
            <span className="py-2">
              <span id={`${id}-${option}`} className="block">
                {label}
              </span>
              <span id={`${id}-${option}-hint`} className="block font-normal text-muted">
                {hint}
              </span>
            </span>
          </button>
        ))}
      </div>
      <p role="status" className="m-0 text-sm text-pending">
        {waits && <span className="mt-2 block">You'll move to Stable at the next release.</span>}
      </p>
      {failed && (
        <p role="alert" className="m-0 mt-2 text-sm text-danger">
          Could not change the updates. The app may be restarting; try again.
        </p>
      )}
      {version && (
        <p className="m-0 mt-2 text-sm text-muted">
          Current version: <span className="font-mono text-ink">{version.name}</span>
        </p>
      )}
    </section>
  );
}

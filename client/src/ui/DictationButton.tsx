import { useEffect, useRef, useState } from "react";
import { BackendRejected, Unreachable } from "../capture/port";
import { MAX_SECONDS, startRecording, type Recording } from "../capture/recorder";
import { Icon } from "./Icon";

type State = { kind: "idle" } | { kind: "starting" } | { kind: "recording"; since: number } | { kind: "transcribing" };

/** The field's text with `spoken` put in at the cursor, a space on each side where it meets a word, and the new cursor. */
export function insertSpoken(text: string, spoken: string, cursor: number): { text: string; cursor: number } {
  const at = Math.max(0, Math.min(cursor, text.length));
  const before = text.slice(0, at);
  const after = text.slice(at);
  const lead = before.length > 0 && !/\s$/.test(before) ? " " : "";
  const trail = after.length > 0 && !/^\s/.test(after) ? " " : "";
  const inserted = `${lead}${spoken}${trail}`;
  return { text: before + inserted + after, cursor: before.length + lead.length + spoken.length };
}

/** Why the microphone or the transcription did not give text, for the composer's notice. */
export function dictationProblem(error: unknown): string {
  if (error instanceof DOMException && (error.name === "NotAllowedError" || error.name === "SecurityError")) {
    return "The microphone is not allowed. Allow it for the assistant in the system's privacy settings, then try again.";
  }
  if (error instanceof DOMException && error.name === "NotFoundError") return "No microphone was found.";
  if (error instanceof Unreachable) return "The backend is unreachable. The recording was not kept: record it again.";
  if (error instanceof BackendRejected) return error.message;
  return "The recording did not work. Try again.";
}

function clock(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

/**
 * The composer's microphone (ADR 0061): press to record, press again to stop. Whisper on the laptop transcribes what
 * was said, and `onText` puts it in the field. The audio stays in the page's memory until the answer, and no longer.
 */
export function DictationButton({
  transcribe,
  onText,
  onProblem,
}: {
  transcribe: (wav: Blob) => Promise<string>;
  onText: (text: string) => void;
  onProblem: (text: string | undefined) => void;
}) {
  const [state, setState] = useState<State>({ kind: "idle" });
  const [seconds, setSeconds] = useState(0);
  const recording = useRef<Recording | undefined>(undefined);

  useEffect(() => () => recording.current?.cancel(), []);

  useEffect(() => {
    if (state.kind !== "recording") return;
    const timer = setInterval(() => {
      const elapsed = Math.floor((Date.now() - state.since) / 1000);
      setSeconds(elapsed);
      if (elapsed >= MAX_SECONDS) void stop();
    }, 250);
    return () => clearInterval(timer);
    // stop() reads the ref; only a new recording restarts the timer.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state]);

  async function start() {
    onProblem(undefined);
    setState({ kind: "starting" });
    try {
      recording.current = await startRecording();
      setSeconds(0);
      setState({ kind: "recording", since: Date.now() });
    } catch (error) {
      setState({ kind: "idle" });
      onProblem(dictationProblem(error));
    }
  }

  async function stop() {
    const current = recording.current;
    recording.current = undefined;
    if (!current) return;
    setState({ kind: "transcribing" });
    try {
      const text = (await transcribe(await current.stop())).trim();
      if (text) onText(text);
      else onProblem("Nothing was heard.");
    } catch (error) {
      onProblem(dictationProblem(error));
    } finally {
      setState({ kind: "idle" });
    }
  }

  const label =
    state.kind === "recording"
      ? `Stop recording (${clock(seconds)})`
      : state.kind === "transcribing"
        ? "Transcribing"
        : "Speak into the message";
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={state.kind === "recording"}
      title={state.kind === "idle" ? "Speak; Whisper on the laptop writes it into the message" : label}
      disabled={state.kind === "starting" || state.kind === "transcribing"}
      onClick={() => void (state.kind === "recording" ? stop() : start())}
      data-state={state.kind}
      className="attach-button dictation-button flex-none self-stretch max-sm:min-w-9 max-sm:px-1"
    >
      <Icon name="microphone" className="h-[18px] w-[18px]" />
      {state.kind === "recording" && <span className="dictation-clock font-mono text-xs">{clock(seconds)}</span>}
      {state.kind === "transcribing" && <span className="dictation-clock font-mono text-xs">…</span>}
    </button>
  );
}

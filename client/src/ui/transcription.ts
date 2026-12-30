import type { SpeechModel, TranscriptionView } from "../capture/port";

/** A size on disk in decimal units, as Hugging Face and Finder show it: 488 MB, 1.6 GB. */
export function size(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  return `${Math.round(bytes / 1e6)} MB`;
}

function chosenModel(view: TranscriptionView): SpeechModel | undefined {
  return view.models.find((model) => model.name === view.model);
}

/** Whether the laptop can transcribe a voice note now: switched on, with the program and the chosen model there. */
export function ready(view: TranscriptionView): boolean {
  if (view.server === "elsewhere") return view.enabled;
  return view.enabled && view.server !== "unconfigured" && view.program !== undefined && chosenModel(view)?.installed === true;
}

/** Why the laptop does not transcribe now, for the phone's settings; undefined when it does. */
export function laptopNote(view: TranscriptionView): string | undefined {
  if (ready(view)) return undefined;
  if (view.server === "unconfigured") return "The laptop is not set up to transcribe. Voice notes wait on this phone.";
  if (!view.enabled) {
    return "Transcription is switched off on the laptop. Voice notes wait on this phone until you switch it on under Features, Voice notes, or transcribe on this phone.";
  }
  return "Whisper is not installed on the laptop. Voice notes wait on this phone until you install it under Features, Voice notes.";
}

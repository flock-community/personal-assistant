import type { SpeechModel, TranscriptionView } from "../capture/port";

/** A size on disk in decimal units, as Hugging Face and Finder show it: 488 MB, 1.6 GB. */
export function size(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  return `${Math.round(bytes / 1e6)} MB`;
}

export function chosenModel(view: TranscriptionView): SpeechModel | undefined {
  return view.models.find((model) => model.name === view.model);
}

function labelOf(view: TranscriptionView, name?: string): string {
  return view.models.find((model) => model.name === name)?.label ?? name ?? "a model";
}

/** Whether the laptop can transcribe a voice note now: switched on, with the program and the chosen model there. */
export function ready(view: TranscriptionView): boolean {
  if (view.server === "elsewhere") return view.enabled;
  return view.enabled && view.server !== "unconfigured" && view.program !== undefined && chosenModel(view)?.installed === true;
}

/** What the Whisper server is doing, in one or two sentences (ADR 0060). */
export function serverLine(view: TranscriptionView): string {
  if (view.server === "unconfigured") {
    return "transcription.base_url is empty in the configuration, so the laptop does not transcribe voice notes.";
  }
  if (view.server === "elsewhere") {
    return "Another program runs the Whisper server, such as make whisper. It keeps its memory until you stop it there.";
  }
  if (!view.enabled) return "Off. The Whisper server does not run and uses no memory.";
  if (view.server === "loading") return `Loading ${labelOf(view, view.serverModel)}.`;
  if (view.server === "running") {
    const model = view.models.find((m) => m.name === view.serverModel);
    const memory = model ? ` It holds about ${size(model.bytes)} of memory,` : " It holds its model in memory,";
    if (view.idleMinutes === 0) return `Transcribing with ${labelOf(view, view.serverModel)}.${memory} and stops when it is done.`;
    const minutes = view.idleMinutes === 1 ? "1 minute" : `${view.idleMinutes} minutes`;
    return `Running with ${labelOf(view, view.serverModel)}.${memory} and stops after ${minutes} with nothing to transcribe.`;
  }
  return "Not running, so it uses no memory. It starts when there is speech to transcribe.";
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

/** The label of the Install button, or undefined when everything the chosen model needs is there. */
export function installLabel(view: TranscriptionView): string | undefined {
  const model = chosenModel(view);
  const needModel = model !== undefined && !model.installed;
  if (view.program === undefined && needModel) return `Install whisper-server and ${model.label} (${size(model.bytes)})`;
  if (view.program === undefined) return "Install whisper-server";
  if (needModel) return `Download ${model.label} (${size(model.bytes)})`;
  return undefined;
}

/** The install's progress in words, or undefined while none runs. */
export function installLine(view: TranscriptionView): string | undefined {
  const install = view.install;
  if (install.state === "program") {
    return `Installing whisper-server${view.installer ? ` with ${view.installer}` : ""}. This takes a few minutes.`;
  }
  if (install.state === "model") {
    const percent = install.totalBytes > 0 ? Math.floor((100 * install.doneBytes) / install.totalBytes) : 0;
    return `Downloading ${labelOf(view, install.model)}: ${percent}% (${size(install.doneBytes)} of ${size(install.totalBytes)}).`;
  }
  return undefined;
}

/** While the install runs or the server loads, the view changes on its own: the page reads it again. */
export function changing(view: TranscriptionView): boolean {
  return view.install.state === "program" || view.install.state === "model" || view.server === "loading";
}

import type { ModelFit, ModelOption } from "../capture/port";

export function gb(bytes: number): string {
  return `${(bytes / 2 ** 30).toFixed(1)} GB`;
}

const FIT_TEXT: Record<ModelFit, string> = {
  PERFECT: "Fits easily",
  GOOD: "Fits",
  MARGINAL: "Fits, tight",
  TOO_TIGHT: "Too large",
};

export function fitText(option: ModelOption): string {
  return FIT_TEXT[option.fit] + (option.expertsOnCpu ? " · experts on CPU" : "");
}

export function startCommand(option: ModelOption): string {
  return `make forget-model && make serve MODEL=${option.serveName}`;
}

export type StartCell = { kind: "use" } | { kind: "command"; command: string } | { kind: "none" };

/** What the Start column offers: the backend switches the model itself, or the user runs the make command. */
export function startCell(switchable: boolean, option: ModelOption): StartCell {
  if (option.running) return { kind: "none" };
  if (switchable && option.onDisk && option.fit !== "TOO_TIGHT") return { kind: "use" };
  return { kind: "command", command: startCommand(option) };
}

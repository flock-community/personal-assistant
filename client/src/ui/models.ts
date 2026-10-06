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

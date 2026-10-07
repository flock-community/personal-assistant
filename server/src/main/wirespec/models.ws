/* The machine the model server runs on. gpuBudgetBytes is what the GPU may hold: unified memory under the macOS wired
   limit, or the VRAM. */
type MachineMemory {
  description: String,
  memoryBytes: Integer,
  gpuBudgetBytes: Integer
}

enum ModelFitLabel { PERFECT, GOOD, MARGINAL, TOO_TIGHT }

/* One catalog model in the form this platform serves. serveName is the name make serve takes. neededBytes is what must
   fit in gpuBudgetBytes; with expertsOnCpu the MoE expert tensors sit in system RAM and are not counted. */
type ModelOption {
  rank: Integer,
  name: String,
  serveName: String,
  license: String,
  sizeBytes: Integer,
  neededBytes: Integer,
  fit: ModelFitLabel,
  expertsOnCpu: Boolean,
  recommended: Boolean,
  onDisk: Boolean,
  running: Boolean
}

/* running is the chat model, also when it is not in the catalog. switchable: the backend can switch it (oMLX, not llama.cpp). */
type ModelsOverview {
  machine: MachineMemory,
  contextTokens: Integer,
  running: String?,
  switchable: Boolean,
  models: ModelOption[]
}

/* 409 hardware-unknown: the backend runs but could not read the machine's memory (sysctl or nvidia-smi failed). */
endpoint GetModels GET /models -> {
  200 -> ModelsOverview
  409 -> Problem
}

type ModelChoice {
  serveName: String
}

/* Switches the chat model to the catalog model with this serveName and answers the overview as it stands afterwards.
   The model is already on disk and does not exceed the GPU budget (fit is not TOO_TIGHT). 409 is used for every refusal
   because the client treats a 5xx as an unreachable backend. Codes: not-supported (the backend runs llama.cpp, which this
   does not switch), unknown-model (not in the catalog), hardware-unknown, not-on-disk, too-large (fit is TOO_TIGHT). */
endpoint ChooseModel POST ModelChoice /models/running -> {
  200 -> ModelsOverview
  409 -> Problem
}

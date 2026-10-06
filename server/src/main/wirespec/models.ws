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

/* running is the model make serve was started with (.model), also when it is not in the catalog. */
type ModelsOverview {
  machine: MachineMemory,
  contextTokens: Integer,
  running: String?,
  models: ModelOption[]
}

/* 409 hardware-unknown: the backend runs but could not read the machine's memory (sysctl or nvidia-smi failed). */
endpoint GetModels GET /models -> {
  200 -> ModelsOverview
  409 -> Problem
}

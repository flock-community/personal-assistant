package community.flock.personalassistant.domain.hardware

const val GIB = 1L shl 30

/** Layers that keep a KV cache. A sliding-window layer keeps at most [window] tokens. */
data class KvLayers(val layers: Int, val kvHeads: Int, val headDim: Int, val window: Int? = null)

/** One downloadable form of a model. [name] is its directory under the model dir and the value make stores in .model. */
data class Weights(val rank: Int, val name: String, val repo: String, val file: String?, val sizeBytes: Long)

data class CatalogModel(
    val name: String,
    val license: String,
    val paramsB: Double,
    val activeParamsB: Double,
    val kvLayers: List<KvLayers>,
    val mlx: Weights?,
    val gguf: Weights?,
)

enum class Engine(val kvBytesPerElement: Double) { OMLX(2.0), LLAMA_CPP(1.0625) }

/** [gpuBudgetBytes]: what the GPU may hold, either unified memory under the macOS wired limit or the VRAM. */
data class Hardware(val description: String, val memoryBytes: Long, val gpuBudgetBytes: Long) {
    companion object {
        /** macOS lets the GPU wire a share of unified memory; iogpu.wired_limit_mb replaces that share when set. */
        fun appleSilicon(chip: String, memoryBytes: Long, wiredLimitMb: Long): Hardware {
            val share = when {
                memoryBytes <= 16 * GIB -> 0.67
                memoryBytes <= 64 * GIB -> 0.75
                else -> 0.80
            }
            val budget = if (wiredLimitMb > 0) wiredLimitMb * (1L shl 20) else (memoryBytes * share).toLong()
            return Hardware(chip, memoryBytes, budget)
        }
    }
}

enum class FitLabel { PERFECT, GOOD, MARGINAL, TOO_TIGHT }

data class ModelFit(
    val model: CatalogModel,
    val weights: Weights,
    val neededBytes: Long,
    val label: FitLabel,
    val expertsOnCpu: Boolean,
    val recommended: Boolean,
)

object ModelFits {
    private const val EMBEDDING_BYTES = GIB
    private const val HEADROOM_BYTES = GIB / 2
    private const val SYSTEM_RESERVE_BYTES = 4 * GIB

    /** One row per model the engine can serve, best rank first. The best-ranked model that fits is recommended. */
    fun of(catalog: List<CatalogModel>, hardware: Hardware, engine: Engine, contextTokens: Int): List<ModelFit> {
        val rows = catalog.mapNotNull { model ->
            val weights = (if (engine == Engine.OMLX) model.mlx else model.gguf) ?: return@mapNotNull null
            fit(model, weights, hardware, engine, contextTokens)
        }.sortedBy { it.weights.rank }
        val best = rows.firstOrNull { it.label != FitLabel.TOO_TIGHT }
        return rows.map { it.copy(recommended = it === best) }
    }

    private fun fit(model: CatalogModel, weights: Weights, hardware: Hardware, engine: Engine, contextTokens: Int): ModelFit {
        val fixed = kvBytes(model, engine, contextTokens) + EMBEDDING_BYTES + HEADROOM_BYTES
        val whole = weights.sizeBytes + fixed
        val moe = model.activeParamsB < model.paramsB
        // llama.cpp can keep a MoE model's expert tensors in system RAM (--n-cpu-moe); the GPU then holds the rest.
        if (engine == Engine.LLAMA_CPP && moe && whole > hardware.gpuBudgetBytes) {
            val onGpu = (weights.sizeBytes * model.activeParamsB / model.paramsB).toLong() + fixed
            val experts = weights.sizeBytes - (onGpu - fixed)
            val label =
                if (experts > hardware.memoryBytes - SYSTEM_RESERVE_BYTES) FitLabel.TOO_TIGHT else label(hardware.gpuBudgetBytes, onGpu)
            return ModelFit(model, weights, onGpu, label, expertsOnCpu = true, recommended = false)
        }
        return ModelFit(model, weights, whole, label(hardware.gpuBudgetBytes, whole), expertsOnCpu = false, recommended = false)
    }

    private fun kvBytes(model: CatalogModel, engine: Engine, contextTokens: Int): Long =
        model.kvLayers.sumOf { group ->
            val tokens = minOf(contextTokens, group.window ?: contextTokens)
            (2.0 * group.layers * group.kvHeads * group.headDim * tokens * engine.kvBytesPerElement).toLong()
        }

    private fun label(budget: Long, needed: Long): FitLabel {
        val ratio = budget.toDouble() / needed
        return when {
            ratio >= 1.5 -> FitLabel.PERFECT
            ratio >= 1.2 -> FitLabel.GOOD
            ratio >= 1.0 -> FitLabel.MARGINAL
            else -> FitLabel.TOO_TIGHT
        }
    }
}

package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Weights
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.exists

/** [modelDir] holds one directory per MLX model; [huggingFaceHub] is the Hugging Face hub cache that holds GGUF files. */
class ModelFiles(private val modelDir: Path, private val huggingFaceHub: Path) : ModelFilesOnDisk {
    override fun present(weights: Weights): Boolean =
        modelDir.resolve(weights.name).resolve("config.json").exists() ||
            (weights.file != null && inHuggingFaceCache(weights.repo, weights.file))

    private fun inHuggingFaceCache(repo: String, file: String): Boolean {
        val snapshots = huggingFaceHub.resolve("models--${repo.replace("/", "--")}").resolve("snapshots")
        return Files.isDirectory(snapshots) && Files.list(snapshots).use { dirs -> dirs.anyMatch { it.resolve(file).exists() } }
    }

    companion object {
        /** Same lookup order as HF_HUB in the Makefile; a blank variable counts as unset. */
        fun huggingFaceHub(hubCache: String?, home: String?, userHome: String): Path =
            hubCache.takeUnless { it.isNullOrBlank() }?.let(Path::of)
                ?: home.takeUnless { it.isNullOrBlank() }?.let { Path.of(it, "hub") }
                ?: Path.of(userHome, ".cache", "huggingface", "hub")
    }
}

package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Weights
import org.springframework.stereotype.Component
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.exists

@Component
class ModelFiles(private val properties: ModelsProperties) : ModelFilesOnDisk {
    override fun present(weights: Weights): Boolean =
        Files.exists(Path.of(properties.modelDir, weights.name, "config.json")) ||
            (weights.file != null && inHuggingFaceCache(weights.repo, weights.file))

    // Same lookup order as HF_HUB in the Makefile.
    private fun inHuggingFaceCache(repo: String, file: String): Boolean {
        val hub =
            System.getenv("HF_HUB_CACHE")
                ?: System.getenv("HF_HOME")?.let { "$it/hub" }
                ?: "${System.getProperty("user.home")}/.cache/huggingface/hub"
        val snapshots = Path.of(hub, "models--${repo.replace("/", "--")}", "snapshots")
        return Files.isDirectory(snapshots) && Files.list(snapshots).use { dirs -> dirs.anyMatch { it.resolve(file).exists() } }
    }
}

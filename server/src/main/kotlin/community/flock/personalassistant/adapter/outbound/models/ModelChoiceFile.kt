package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.ModelChoiceWriter
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING

/** The .model file make reads: the model name and a newline. Without a [path] it refuses to write. */
class ModelChoiceFile(private val path: Path?) : ModelChoiceWriter {
    override val available = path != null

    override fun save(serveName: String) {
        checkNotNull(path) { "personal-assistant.models.choice-file is not set" }
        val temp = path.resolveSibling("${path.fileName}.tmp")
        try {
            Files.writeString(temp, "$serveName\n")
            Files.move(temp, path, ATOMIC_MOVE, REPLACE_EXISTING)
        } finally {
            Files.deleteIfExists(temp)
        }
    }
}

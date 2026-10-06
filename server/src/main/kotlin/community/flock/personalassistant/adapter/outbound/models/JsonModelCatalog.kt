package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.ModelCatalog
import community.flock.personalassistant.domain.hardware.CatalogModel
import community.flock.personalassistant.domain.hardware.KvLayers
import community.flock.personalassistant.domain.hardware.Weights
import org.springframework.stereotype.Component
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.nio.file.Path

// Reads the file on every call: it has a handful of entries and may change while the backend runs.
@Component
class JsonModelCatalog(properties: ModelsProperties) : ModelCatalog {
    private val path = Path.of(properties.catalog)
    private val json = JsonMapper.builder().build()

    override fun all(): List<CatalogModel> = json.readTree(path.toFile()).values().map { it.toModel() }

    private fun JsonNode.required(key: String): JsonNode = get(key) ?: error("models.json: missing $key")

    private fun JsonNode.toModel() =
        CatalogModel(
            name = required("name").asString(),
            rank = required("rank").asInt(),
            license = required("license").asString(),
            paramsB = required("params_b").asDouble(),
            activeParamsB = required("active_params_b").asDouble(),
            kvLayers = required("kv_layers").values().map { it.toKvLayers() },
            mlx = weights("mlx"),
            gguf = weights("gguf"),
        )

    private fun JsonNode.toKvLayers() =
        KvLayers(
            layers = required("layers").asInt(),
            kvHeads = required("kv_heads").asInt(),
            headDim = required("head_dim").asInt(),
            window = get("window")?.asInt(),
        )

    private fun JsonNode.weights(format: String): Weights? =
        get(format)?.let {
            Weights(it.required("name").asString(), it.required("repo").asString(), it.get("file")?.asString(), it.required("size_bytes").asLong())
        }
}

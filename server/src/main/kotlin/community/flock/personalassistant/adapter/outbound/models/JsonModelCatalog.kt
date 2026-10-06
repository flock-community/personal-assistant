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

    override fun all(): List<CatalogModel> = json.readTree(path.toFile()).values().map { it.toModel() }.toList()

    private fun JsonNode.toModel() =
        CatalogModel(
            name = get("name").asString(),
            rank = get("rank").asInt(),
            license = get("license").asString(),
            paramsB = get("params_b").asDouble(),
            activeParamsB = get("active_params_b").asDouble(),
            kvLayers = get("kv_layers").values().map { it.toKvLayers() }.toList(),
            mlx = weights("mlx"),
            gguf = weights("gguf"),
        )

    private fun JsonNode.toKvLayers() =
        KvLayers(
            layers = get("layers").asInt(),
            kvHeads = get("kv_heads").asInt(),
            headDim = get("head_dim").asInt(),
            window = get("window")?.asInt(),
        )

    private fun JsonNode.weights(format: String): Weights? =
        get(format)?.let {
            Weights(it.get("name").asString(), it.get("repo").asString(), it.get("file")?.asString(), it.get("size_bytes").asLong())
        }
}

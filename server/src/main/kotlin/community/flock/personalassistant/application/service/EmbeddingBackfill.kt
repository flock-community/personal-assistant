package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import io.micrometer.observation.ObservationRegistry
import org.slf4j.LoggerFactory
import org.springframework.boot.context.event.ApplicationReadyEvent
import org.springframework.context.event.EventListener
import org.springframework.stereotype.Service

/**
 * ADR 0017, Backfill: at start, embeds each current Fact that has no embedding. These are Facts written while the
 * embedding model did not answer, or before Facts had embeddings. Stops at the first failure; the next start continues.
 */
@Service
class EmbeddingBackfill(
    private val facts: FactStore,
    private val model: ModelGateway,
    private val observations: ObservationRegistry,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    @EventListener(ApplicationReadyEvent::class)
    fun embedMissing() {
        var embedded = 0
        while (true) {
            val batch = facts.findCurrentWithoutEmbedding(BATCH_SIZE).ifEmpty { break }
            val embeddings =
                try {
                    observations.step("model.embed") { step ->
                        model.embedStatements(batch.map { it.statement }).also { step.count("texts", batch.size) }
                    }
                } catch (e: RuntimeException) {
                    log.warn("Embedding {} Facts at start failed: {}; the next start tries again", batch.size, e.javaClass.name)
                    break
                }
            batch.zip(embeddings).forEach { (fact, embedding) -> facts.setEmbedding(fact.id, embedding) }
            embedded += batch.size
        }
        log.debug("backfilled embeddings facts={}", embedded)
    }

    private companion object {
        const val BATCH_SIZE = 32
    }
}

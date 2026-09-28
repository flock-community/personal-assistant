package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.BackstoryClassifier
import community.flock.personalassistant.domain.extraction.ExtractedStatement
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.extraction.withBackstoryReclassified
import org.slf4j.LoggerFactory

/**
 * PER-106 candidate (a) prototype: wires [BackstoryClassifier] into an Extraction answer when
 * `extraction.classify-backstory-separately` is on. With [enabled] false, [apply] returns [ExtractionReply] unchanged
 * and never calls the port — the default path is byte-for-byte what it is today. Off by default; unmeasured.
 */
class BackstoryReclassification(private val classifier: BackstoryClassifier) {
    private val log = LoggerFactory.getLogger(javaClass)

    fun apply(answer: ExtractionReply, enabled: Boolean): ExtractionReply =
        if (!enabled) answer else answer.withBackstoryReclassified(::classifyOrKeep)

    // A failed or malformed classifying call falls back to Extraction's own mark for that one Statement, rather than
    // failing the whole Extraction turn over a prototype call.
    private fun classifyOrKeep(statement: ExtractedStatement): Boolean =
        try {
            classifier.classify(statement.text)
        } catch (e: RuntimeException) {
            log.warn("Backstory classifying call failed: {}; keeping Extraction's own mark", e.javaClass.name)
            statement.backstory
        }
}

package community.flock.personalassistant.application.port.outbound

/**
 * PER-106 candidate (a): decides Backstory for one Statement in its own grammar-constrained call (ADR 0005), instead
 * of the main Extraction response deciding it inline. Off by default (`extraction.classify-backstory-separately`) —
 * a prototype built to be measured later, not measured yet.
 */
interface BackstoryClassifier {
    /** True when [statement] — Extraction's own stand-alone sentence — is Backstory by the domain rule. */
    fun classify(statement: String): Boolean
}

/** The classifying call answered, but its output does not parse. */
class UnparseableBackstoryClassification(cause: Throwable) : RuntimeException(cause)

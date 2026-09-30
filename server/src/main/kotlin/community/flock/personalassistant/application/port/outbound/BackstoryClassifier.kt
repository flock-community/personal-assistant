package community.flock.personalassistant.application.port.outbound

/**
 * PER-106 candidate (a): decides Backstory for one Statement in its own grammar-constrained call (ADR 0005), instead
 * of the main Extraction response deciding it inline. Off by default (`extraction.classify-backstory-separately`) —
 * a prototype built to be measured later, not measured yet.
 */
interface BackstoryClassifier {
    /**
     * True when [statement] — Extraction's own stand-alone sentence — is Backstory by the domain rule.
     *
     * [temperature]/[topP]/[seed] override oMLX's decoding defaults for this call only (PER-109's greedy-vs-sampled
     * measurement, driven by [community.flock.personalassistant.eval.BackstoryClassifierEvaluation]). Left null, this
     * call sends none of them — the shipped classify path is unchanged.
     */
    fun classify(statement: String, temperature: Double? = null, topP: Double? = null, seed: Int? = null): Boolean
}

/** The classifying call answered, but its output does not parse. */
class UnparseableBackstoryClassification(cause: Throwable) : RuntimeException(cause)

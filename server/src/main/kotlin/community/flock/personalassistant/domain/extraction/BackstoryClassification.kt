package community.flock.personalassistant.domain.extraction

/**
 * PER-106 candidate (a): the prompt of one classifying call, deciding Backstory for a single Statement instead of the
 * main Extraction response deciding it inline (ADR 0005's schema-field-order rule applies here: a field generated
 * once before N array items decides once for all N; a call scoped to exactly one Statement avoids that, which is
 * part of why this is a call per Statement and not a batched one).
 *
 * Context is the Statement's own text, nothing else. A Statement already "stands alone" (ExtractionPrompts' own
 * instruction resolves pronouns and fixes grammar before this point), and the domain rule for Backstory turns only on
 * what the sentence itself says — a lasting fact about the user's own life, versus a plan or something that will pass
 * — not on the conversation it came from. The original Message is left out on purpose: it would cost tokens and
 * latency for no resolving power on this decision.
 */
data class BackstoryClassificationPrompt(val instruction: String, val statement: String)

data class BackstoryClassificationReply(val backstory: Boolean)

object BackstoryClassificationPrompts {
    fun build(statement: String) = BackstoryClassificationPrompt(INSTRUCTION, statement)

    // The domain rule, not the evaluation's cases: this restates Extraction.kt's own "backstory" instruction and
    // CONTEXT.md's Backstory/Preference/Subject entries, with examples on topics that do not appear in
    // server/src/eval/resources/extraction-cases.json (checked; see the PER-106 comment this prototype records).
    private val INSTRUCTION =
        """
        Decide whether the Statement below is Backstory. Backstory is a durable fact about the user's own life that
        matters whatever the conversation is about: their work, where and with whom they live, their family, their
        health, their history. What a friend of years would know without asking. A preference for how the assistant
        should treat the user is never Backstory. A plan or something that will pass is never Backstory, even in a
        durable category such as health or work. A Statement about someone else in the user's life is not itself
        Backstory — Backstory is about the user; only the user's own lasting relation to that person is.

        Examples.
        Statement: "Teun is my closest friend." -> {"backstory": true}
        Statement: "Teun works as an electrician in Groningen." -> {"backstory": false}
        Statement: "I have a peanut allergy." -> {"backstory": true}
        Statement: "I sprained my ankle last week." -> {"backstory": false}
        Statement: "I opened my own bakery this spring." -> {"backstory": true}
        Statement: "I'm thinking about opening my own bakery next year." -> {"backstory": false}
        Statement: "I'd like you to explain things with diagrams when possible." -> {"backstory": false}
        """.trimIndent()
}

/**
 * Replaces each Statement's [ExtractedStatement.backstory] with the answer of its own classifying call, instead of
 * the value the main Extraction response set. Pure: [classify] is a parameter (ADR 0012), so this is testable without
 * a model. A blank-text Statement is left alone; [ExtractionReply.plan] drops it regardless.
 */
fun ExtractionReply.withBackstoryReclassified(classify: (ExtractedStatement) -> Boolean): ExtractionReply =
    copy(statements = statements.map { if (it.text.isBlank()) it else it.copy(backstory = classify(it)) })

package community.flock.personalassistant.eval

/** A run of the backend with the context.parts switches it starts with. Comparing variants shows what a part contributes. */
enum class Variant(val key: String, val args: List<String>) {
    FULL("full", emptyList()),
    NO_STATE("no-state", listOf("--context.parts.session-state=false")),
    NO_RECALL("no-recall", listOf("--context.parts.recalled=false")),
    NO_CONSOLIDATION("no-consolidation", listOf("--context.parts.thread-summaries=false")),
    NO_BACKSTORY("no-backstory", listOf("--context.parts.backstory=false")),
    ;

    companion object {
        /** Variants by comma-separated key, such as "full,no-recall". */
        fun parse(keys: String): List<Variant> = keys.split(",").map { key -> entries.single { it.key == key.trim() } }
    }
}

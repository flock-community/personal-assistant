package community.flock.personalassistant.domain.context

private val boundaries =
    listOf(
        Regex("\n\\s*\n") to "\n\n",
        Regex("(?<=[.!?])\\s+") to " ",
        Regex("\\s+") to " ",
    )

/** Splits [text] into chunks of at most [max] tokens: at paragraphs, then sentence ends, then words, then characters. */
fun split(text: String, max: Int, tokens: TokenCounter): List<String> = split(text, max, tokens, 0)

private fun split(text: String, max: Int, tokens: TokenCounter, level: Int): List<String> {
    if (tokens.count(text) <= max) return listOf(text)
    if (level == boundaries.size) return cut(text, max, tokens)

    val (boundary, joiner) = boundaries[level]
    val pieces = text.split(boundary).filter { it.isNotBlank() }.flatMap { split(it, max, tokens, level + 1) }
    return pieces.fold(mutableListOf()) { chunks, piece ->
        val joined = chunks.lastOrNull()?.let { it + joiner + piece }
        if (joined != null && tokens.count(joined) <= max) chunks[chunks.lastIndex] = joined else chunks += piece
        chunks
    }
}

private fun cut(text: String, max: Int, tokens: TokenCounter): List<String> {
    val chunks = mutableListOf<String>()
    var rest = text
    while (rest.isNotEmpty()) {
        val length = (rest.length downTo 1).first { tokens.count(rest.take(it)) <= max }
        chunks += rest.take(length)
        rest = rest.drop(length)
    }
    return chunks
}

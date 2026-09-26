package community.flock.personalassistant.adapter.outbound.persistence

// Mirrors how the unicode61 tokenizer reads a Statement when facts_fts indexes it: a run of letters or digits is a
// token, everything else (whitespace, apostrophes, punctuation) is a separator. Splitting the query the same way,
// instead of on whitespace, keeps a token like "knee's," from becoming the quoted phrase "knee's,", which unicode61
// reads as the two-token phrase "knee s" and matches only a Statement with "knee" immediately followed by "s".
private val TOKEN = Regex("[\\p{L}\\p{N}]+")

// FTS5's bm25() sums one score per matched phrase, so an unfiltered function word contributes score of its own,
// drowning out the content words that actually identify a Fact. These are the function words of English and Dutch,
// the two languages a Statement is written in (ADR 0017).
private val STOPWORDS = setOf(
    // English
    "a", "an", "the", "and", "or", "but", "if", "so", "of", "to", "in", "on", "at", "for", "with", "from", "by", "as",
    "i", "you", "he", "she", "it", "we", "they", "me", "him", "her", "us", "them",
    "my", "your", "his", "its", "our", "their",
    "this", "that", "these", "those",
    "what", "which", "who", "whom", "when", "where", "why", "how",
    "am", "is", "are", "was", "were", "be", "been", "being",
    "do", "does", "did", "doing", "done",
    "have", "has", "had", "having",
    "can", "could", "will", "would", "shall", "should", "may", "might", "must",
    "not", "no", "nor",
    "again", "about", "into", "than", "then", "there", "here",
    // Dutch
    "de", "het", "een",
    "en", "of", "maar", "als", "dan",
    "van", "voor", "met", "aan", "te", "op", "bij", "door", "over", "uit", "naar",
    "ik", "jij", "je", "u", "hij", "zij", "ze", "wij", "we",
    "mijn", "jouw", "zijn", "haar", "onze", "ons", "hun",
    "dit", "dat", "deze", "die",
    "wat", "wie", "hoe", "waar", "wanneer",
    "ben", "was", "waren",
    "heb", "heeft", "hebben", "had", "hadden",
    "kan", "moet", "wil",
    "niet", "geen",
    "er", "daar", "ook",
)

/**
 * The Recall keyword arm's FTS5 MATCH argument for [query]: each content word of [query] quoted as its own FTS5
 * phrase, OR'd together, so a Fact matches on sharing any one of them (query-side only; facts_fts keeps the
 * unicode61 tokenizer and needs no rebuild). Null when [query] has no content word, so the caller can skip the
 * keyword search and leave Recall's vector arm to run alone, rather than run a MATCH that can only return nothing.
 */
internal fun toFtsMatchQuery(query: String): String? {
    val tokens = TOKEN.findAll(query).map { it.value }.filter { it.lowercase() !in STOPWORDS }.toList()
    if (tokens.isEmpty()) return null
    return tokens.joinToString(" OR ") { "\"$it\"" }
}

package community.flock.personalassistant.connector.gmail

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.nio.charset.Charset
import java.util.Base64

internal fun JsonArray?.orEmpty(): JsonArray = this ?: JsonArray(emptyList())

// Reads a Gmail message payload: header lookup and the plain-text body.
object MessageText {
    // Raw text handed to the HTML stripper; anything beyond is dropped before any pattern runs.
    const val MAX_RAW_BODY_CHARS = 200_000

    fun header(
        payload: JsonObject,
        name: String,
    ): String =
        (payload["headers"] as? JsonArray)
            .orEmpty()
            .map { it.jsonObject }
            .firstOrNull { it["name"]?.jsonPrimitive?.content.equals(name, ignoreCase = true) }
            ?.get("value")
            ?.jsonPrimitive
            ?.content
            .orEmpty()

    // Prefers a non-blank text/plain part anywhere in the tree; falls back to the first non-blank text/html part with its
    // markup stripped.
    fun body(payload: JsonObject): String =
        findText(payload, "text/plain")
            ?: findText(payload, "text/html")?.let(::stripHtml)
            ?: ""

    private fun findText(
        part: JsonObject,
        mimeType: String,
    ): String? {
        if (part["mimeType"]?.jsonPrimitive?.content == mimeType) {
            (part["body"] as? JsonObject)?.get("data")?.let { it as? JsonPrimitive }?.let { decode(part, it.content) }
                ?.takeIf { it.isNotBlank() }
                ?.let { return it }
        }
        return (part["parts"] as? JsonArray)?.firstNotNullOfOrNull { findText(it.jsonObject, mimeType) }
    }

    // The decoder accepts padded and unpadded base64url. The charset comes from the part's Content-Type, UTF-8 otherwise.
    private fun decode(
        part: JsonObject,
        data: String,
    ): String =
        String(Base64.getUrlDecoder().decode(data), charset(part)).take(MAX_RAW_BODY_CHARS)

    private fun charset(part: JsonObject): Charset =
        CHARSET.find(header(part, "Content-Type"))
            ?.groupValues
            ?.get(1)
            ?.let { runCatching { Charset.forName(it) }.getOrNull() }
            ?: Charsets.UTF_8

    // Every pattern is bounded or ends at \z, so unclosed markup and floods of '<' cannot run away.
    internal fun stripHtml(html: String): String =
        html
            .take(MAX_RAW_BODY_CHARS)
            .replace(Regex("(?s)<!--.*?(-->|\\z)"), "")
            .replace(Regex("(?is)<(script|style)\\b[^>]{0,2000}>.*?(</\\1\\s*>|\\z)"), "")
            .replace(Regex("(?is)<head\\b[^>]{0,2000}>.*?(</head\\s*>|\\z)"), "")
            .replace(Regex("(?i)<br\\s{0,20}/?>|</p>|</div>|</tr>|</li>"), "\n")
            .replace(Regex("<[^<>]{0,2000}>"), "")
            .replace("&nbsp;", " ")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
            .lines()
            .joinToString("\n") { it.trim() }
            .replace(Regex("\n{3,}"), "\n\n")
            .trim()

    private val CHARSET = Regex("""charset\s*=\s*"?([A-Za-z0-9_.:-]+)""", RegexOption.IGNORE_CASE)
}

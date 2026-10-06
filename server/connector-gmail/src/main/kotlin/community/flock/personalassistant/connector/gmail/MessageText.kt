package community.flock.personalassistant.connector.gmail

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.util.Base64

// Reads a Gmail message payload: header lookup and the plain-text body.
object MessageText {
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

    // Prefers a text/plain part anywhere in the tree; falls back to the first text/html part with its markup stripped.
    fun body(payload: JsonObject): String =
        findPart(payload, "text/plain")?.let(::decode)
            ?: findPart(payload, "text/html")?.let { stripHtml(decode(it)) }
            ?: ""

    private fun findPart(
        part: JsonObject,
        mimeType: String,
    ): JsonObject? {
        val hasData = (part["body"] as? JsonObject)?.get("data") is JsonPrimitive
        if (part["mimeType"]?.jsonPrimitive?.content == mimeType && hasData) return part
        return (part["parts"] as? JsonArray)?.firstNotNullOfOrNull { findPart(it.jsonObject, mimeType) }
    }

    private fun decode(part: JsonObject): String =
        String(Base64.getUrlDecoder().decode(part["body"]!!.jsonObject["data"]!!.jsonPrimitive.content), Charsets.UTF_8)

    internal fun stripHtml(html: String): String =
        html
            .replace(Regex("(?is)<(script|style)[^>]*>.*?</\\1>"), "")
            .replace(Regex("(?i)<br\\s*/?>|</p>|</div>|</tr>|</li>"), "\n")
            .replace(Regex("<[^>]*>"), "")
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

    private fun JsonArray?.orEmpty(): JsonArray = this ?: JsonArray(emptyList())
}

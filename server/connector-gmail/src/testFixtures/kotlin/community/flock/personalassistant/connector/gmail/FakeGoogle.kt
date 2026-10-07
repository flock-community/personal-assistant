package community.flock.personalassistant.connector.gmail

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.URLDecoder
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList

// A stand-in for the Gmail API and Google's token endpoint on an ephemeral loopback port. All mail is invented.
class FakeGoogle : AutoCloseable {
    data class Request(
        val method: String,
        val path: String,
        val query: Map<String, List<String>>,
        val authorization: String?,
        val form: Map<String, String>,
        val body: String = "",
    )

    val requests = CopyOnWriteArrayList<Request>()
    var accessToken = "fake-access-token-1"
    var accessTokenLifetimeSeconds = 3600
    var refreshToken: String? = "fake-refresh-token"
    val mails = CopyOnWriteArrayList(MAILS)

    // Label id to name, and the label ids each mail carries. modify changes the second.
    val labels = CopyOnWriteArrayList(LABELS)
    val labelIdsOfMail = ConcurrentHashMap<String, Set<String>>(mapOf("m-plain" to setOf("INBOX", "UNREAD"), "m-html" to setOf("INBOX")))

    // When set, a 200 answer carries this body instead of the generated one.
    var listingBody: String? = null
    var messageBody: String? = null
    var labelsBody: String? = null

    // Gmail answers this late, to stand in for a service that hangs.
    @Volatile
    var gmailDelayMillis = 0L

    private val server = HttpServer.create(InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0)
    val baseUrl: String get() = "http://127.0.0.1:${server.address.port}"

    val tokenRequests: List<Request> get() = requests.filter { it.path == "/token" }
    val gmailRequests: List<Request> get() = requests.filter { it.path.startsWith("/gmail/") }
    val modifyRequests: List<Request> get() = requests.filter { it.method == "POST" && it.path.endsWith("/modify") }

    init {
        server.executor = java.util.concurrent.Executors.newCachedThreadPool()
        server.createContext("/") { exchange -> handle(exchange) }
        server.start()
    }

    private fun handle(exchange: HttpExchange) {
        val rawBody = exchange.requestBody.readBytes().toString(Charsets.UTF_8)
        val form = parseForm(rawBody).mapValues { it.value.first() }
        val request =
            Request(
                exchange.requestMethod,
                exchange.requestURI.path,
                parseForm(exchange.requestURI.rawQuery.orEmpty()),
                exchange.requestHeaders.getFirst("Authorization"),
                form,
                rawBody,
            )
        requests += request
        if (request.path.startsWith("/gmail/")) Thread.sleep(gmailDelayMillis)
        val (status, body) = route(request)
        val bytes = body.toByteArray()
        exchange.responseHeaders.add("Content-Type", "application/json")
        exchange.sendResponseHeaders(status, bytes.size.toLong())
        exchange.responseBody.use { it.write(bytes) }
    }

    private fun route(request: Request): Pair<Int, String> =
        when {
            request.path == "/token" -> tokenResponse(request)
            request.authorization != "Bearer $accessToken" -> 401 to """{"error":{"code":401}}"""
            request.method == "POST" && MODIFY_PATH.matches(request.path) -> modify(request)
            request.method != "GET" -> 405 to "{}"
            request.path == "/gmail/v1/users/me/labels" -> 200 to (labelsBody ?: """{"labels":[${labels.joinToString(",") { """{"id":"${it.id}","name":"${it.name}","type":"${it.type}"}""" }}]}""")
            request.path == "/gmail/v1/users/me/messages" -> 200 to (listingBody ?: listing(request.query["maxResults"]?.first()?.toInt() ?: 100))
            request.path.startsWith("/gmail/v1/users/me/messages/") -> messageBody?.let { 200 to it } ?: message(request.path.substringAfterLast("/"), request.query["format"]?.first())
            else -> 404 to "{}"
        }

    private fun modify(request: Request): Pair<Int, String> {
        val id = request.path.removePrefix("/gmail/v1/users/me/messages/").removeSuffix("/modify")
        if (mails.none { it.id == id }) return 404 to "{}"
        val body = Json.parseToJsonElement(request.body).jsonObject
        fun ids(key: String) = body[key]?.jsonArray.orEmpty().map { it.jsonPrimitive.content }
        val unknown = (ids("addLabelIds") + ids("removeLabelIds")).filter { wanted -> labels.none { it.id == wanted } }
        if (unknown.isNotEmpty()) return 400 to """{"error":{"code":400}}"""
        val updated = labelIdsOfMail.getOrDefault(id, emptySet()) + ids("addLabelIds") - ids("removeLabelIds").toSet()
        labelIdsOfMail[id] = updated
        return 200 to """{"id":"$id","threadId":"t-$id","labelIds":[${updated.joinToString(",") { "\"$it\"" }}]}"""
    }

    private fun tokenResponse(request: Request): Pair<Int, String> =
        when (request.form["grant_type"]) {
            "refresh_token" ->
                if (request.form["refresh_token"] == refreshToken) {
                    200 to """{"access_token":"$accessToken","expires_in":$accessTokenLifetimeSeconds,"token_type":"Bearer"}"""
                } else {
                    400 to """{"error":"invalid_grant"}"""
                }
            "authorization_code" -> 200 to """{"access_token":"$accessToken","refresh_token":"granted-refresh-token","expires_in":3600}"""
            else -> 400 to """{"error":"unsupported_grant_type"}"""
        }

    private fun listing(maxResults: Int): String =
        """{"messages":[${mails.take(maxResults).joinToString(",") { """{"id":"${it.id}","threadId":"t-${it.id}"}""" }}]}"""

    private fun message(
        id: String,
        format: String?,
    ): Pair<Int, String> {
        val mail = mails.firstOrNull { it.id == id } ?: return 404 to "{}"
        val headers = if (format == "full") mail.headers else mail.headers.filterKeys { it in listOf("From", "Subject", "Date") }
        val headersJson = headers.entries.joinToString(",") { (k, v) -> """{"name":"$k","value":"$v"}""" }
        return 200 to """{"id":"$id","snippet":"${mail.snippet}","payload":{"mimeType":"${mail.payloadMimeType}","headers":[$headersJson],"parts":[${mail.parts}]}}"""
    }

    override fun close() = server.stop(0)

    private fun parseForm(raw: String): Map<String, List<String>> =
        raw
            .split("&")
            .filter { it.contains("=") }
            .groupBy({ it.substringBefore("=") }, { URLDecoder.decode(it.substringAfter("="), Charsets.UTF_8) })

    class LabelDef(
        val id: String,
        val name: String,
        val type: String,
    )

    class Mail(
        val id: String,
        val snippet: String,
        val headers: Map<String, String>,
        val payloadMimeType: String,
        val parts: String,
    )

    companion object {
        private val MODIFY_PATH = Regex("/gmail/v1/users/me/messages/[A-Za-z0-9_-]+/modify")

        val LABELS =
            listOf("INBOX", "STARRED", "IMPORTANT", "UNREAD", "TRASH", "SPAM", "SENT", "DRAFT").map { LabelDef(it, it, "system") } +
                listOf(LabelDef("Label_1", "Paid", "user"), LabelDef("Label_2", "Waiting", "user"))

        private fun b64(text: String) = Base64.getUrlEncoder().encodeToString(text.toByteArray())

        fun encodeBase64Url(text: String, charset: java.nio.charset.Charset = Charsets.UTF_8, padded: Boolean = true): String =
            Base64.getUrlEncoder().let { if (padded) it else it.withoutPadding() }.encodeToString(text.toByteArray(charset))

        const val PLAIN_BODY = "Hi Test Person, the invented invoice INV-0001 is due on Friday. Regards, Fake Sender"
        const val HTML_ONLY_TEXT = "Your invented parcel PKG-42 is out for delivery."

        val MAILS =
            listOf(
                Mail(
                    "m-plain",
                    "the invented invoice INV-0001 is due",
                    mapOf("From" to "Fake Sender <fake.sender@example.invalid>", "To" to "test.person@example.invalid", "Subject" to "Invoice INV-0001", "Date" to "Mon, 5 Oct 2026 09:00:00 +0000"),
                    "multipart/alternative",
                    """{"mimeType":"text/plain","body":{"data":"${b64(PLAIN_BODY)}"}},{"mimeType":"text/html","body":{"data":"${b64("<p>HTML twin that must not win</p>")}"}}""",
                ),
                Mail(
                    "m-html",
                    "Your invented parcel",
                    mapOf("From" to "Parcel Fake <parcels@example.invalid>", "To" to "test.person@example.invalid", "Subject" to "Parcel PKG-42", "Date" to "Tue, 6 Oct 2026 10:30:00 +0000"),
                    "multipart/alternative",
                    """{"mimeType":"text/html","body":{"data":"${b64("<html><style>p{color:red}</style><body><p>Your invented <b>parcel</b> PKG-42 is out for delivery.</p></body></html>")}"}}""",
                ),
            )
    }
}

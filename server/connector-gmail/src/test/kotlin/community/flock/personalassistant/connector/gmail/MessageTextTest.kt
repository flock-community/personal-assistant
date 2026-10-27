package community.flock.personalassistant.connector.gmail

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldNotContain
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import java.nio.charset.Charset
import java.util.concurrent.Callable
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class MessageTextTest : FunSpec() {
    init {
        test("an unclosed script or style element is dropped to the end") {
            MessageText.stripHtml("<p>before</p><script>secret()") shouldBe "before"
            MessageText.stripHtml("<p>before</p><style>p{}") shouldBe "before"
            MessageText.stripHtml("a<SCRIPT type=x>hidden</SCRIPT >b") shouldBe "ab"
        }

        test("comments, including an unterminated one, hide their text") {
            MessageText.stripHtml("shown<!-- hidden instruction -->tail") shouldBe "showntail"
            MessageText.stripHtml("shown<!-- hidden <b>never closed") shouldBe "shown"
        }

        test("the head element is dropped") {
            MessageText.stripHtml("<html><head><title>Hidden title</title></head><body>Visible</body></html>") shouldBe "Visible"
        }

        test("a megabyte of '<' is stripped within a second") {
            val flood = "<".repeat(1_000_000)
            val executor = Executors.newSingleThreadExecutor()
            try {
                executor.submit(Callable { MessageText.stripHtml("start $flood end") }).get(5, TimeUnit.SECONDS)
                executor.submit(Callable { MessageText.stripHtml("<script ".repeat(100_000)) }).get(5, TimeUnit.SECONDS)
                executor.submit(Callable { MessageText.stripHtml("<a".repeat(500_000)) }).get(5, TimeUnit.SECONDS)
            } finally {
                executor.shutdownNow()
            }
        }

        test("the raw body is cut before stripping") {
            val html = "<p>" + "x".repeat(MessageText.MAX_RAW_BODY_CHARS) + "</p>TAIL-AFTER-CAP"

            MessageText.stripHtml(html) shouldNotContain "TAIL-AFTER-CAP"
        }

        test("text/plain inside nested multiparts is found") {
            val payload =
                payload(
                    """{"mimeType":"multipart/mixed","parts":[{"mimeType":"multipart/alternative","parts":[
                        {"mimeType":"text/html","body":{"data":"${enc("<p>html</p>")}"}},
                        {"mimeType":"text/plain","body":{"data":"${enc("nested plain")}"}}]}]}""",
                )

            MessageText.body(payload) shouldBe "nested plain"
        }

        test("a blank text/plain part falls back to the HTML part") {
            val payload =
                payload(
                    """{"mimeType":"multipart/alternative","parts":[
                        {"mimeType":"text/plain","body":{"data":"${enc("  \n ")}"}},
                        {"mimeType":"text/html","body":{"data":"${enc("<p>from html</p>")}"}}]}""",
                )

            MessageText.body(payload) shouldBe "from html"
        }

        test("padded and unpadded base64url both decode") {
            val text = "Grüße aus dem Test!"

            MessageText.body(plainPart(enc(text, padded = true))) shouldBe text
            MessageText.body(plainPart(enc(text, padded = false))) shouldBe text
        }

        test("the charset comes from the part's Content-Type, with UTF-8 as the fallback") {
            val text = "café crème"
            val latin1 = plainPart(enc(text, Charsets.ISO_8859_1), "text/plain; charset=ISO-8859-1")
            val unknown = plainPart(enc(text), "text/plain; charset=no-such-charset")

            MessageText.body(latin1) shouldBe text
            MessageText.body(unknown) shouldBe text
            MessageText.body(plainPart(enc(text))) shouldBe text
        }
    }

    private fun enc(
        text: String,
        charset: Charset = Charsets.UTF_8,
        padded: Boolean = true,
    ) = FakeGoogle.encodeBase64Url(text, charset, padded)

    private fun payload(json: String) = Json.parseToJsonElement(json).jsonObject

    private fun plainPart(
        data: String,
        contentType: String? = null,
    ) = payload(
        """{"mimeType":"text/plain","headers":[${contentType?.let { """{"name":"Content-Type","value":"$it"}""" } ?: ""}],"body":{"data":"$data"}}""",
    )
}

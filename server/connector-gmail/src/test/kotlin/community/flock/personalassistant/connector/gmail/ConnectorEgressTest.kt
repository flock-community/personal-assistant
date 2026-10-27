package community.flock.personalassistant.connector.gmail

import com.tngtech.archunit.core.importer.ClassFileImporter
import com.tngtech.archunit.core.importer.ImportOption
import com.tngtech.archunit.lang.syntax.ArchRuleDefinition.noClasses
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.io.File
import java.net.URI

// ADR 0022: the Connector reaches only Google's Gmail and OAuth hosts, through one HTTP client class.
// Not covered: libraries that open their own connections, and a base URL overridden by an environment variable at start-up.
class ConnectorEgressTest : FunSpec() {
    init {
        test("only HttpTransport uses an HTTP client or a socket") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant.connector.gmail")

            noClasses()
                .that()
                .doNotHaveFullyQualifiedName(HttpTransport::class.java.name)
                .should()
                .dependOnClassesThat()
                .resideInAnyPackage(
                    "java.net.http..",
                    "java.nio.channels..",
                    "io.ktor.client..",
                    "org.apache.hc..",
                    "okhttp3..",
                ).orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.Socket::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.DatagramSocket::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.URL::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.URLConnection::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.HttpURLConnection::class.java.name)
                .orShould()
                .callMethod(URI::class.java, "toURL")
                .check(classes)
        }

        test("the only hosts written in the source are Gmail, the OAuth token endpoint and the consent page the user opens, plus the loopback redirect") {
            val hosts =
                mainSources()
                    .flatMap { file -> HOST_LITERAL.findAll(file.readText()).map { it.groupValues[1] } }
                    .toSet()

            hosts shouldBe setOf("gmail.googleapis.com", "oauth2.googleapis.com", "accounts.google.com", "www.googleapis.com", "127.0.0.1")
        }

        test("the consent page host and the scope URL appear only in the consent flow, which never contacts them") {
            val outsideConsent = mainSources().filter { it.name != "Consent.kt" }.map { it.readText() }

            outsideConsent.none { "accounts.google.com" in it || "www.googleapis.com" in it } shouldBe true
        }

        test("HttpTransport sends GET and POST only, and only GmailApi posts to Gmail, to the modify path of one message") {
            val transport = mainSources().single { it.name == "HttpTransport.kt" }.readText()
            listOf(".PUT(", ".DELETE(", ".method(", "HttpMethod").none { it in transport } shouldBe true

            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant.connector.gmail")
            noClasses()
                .that()
                .doNotHaveFullyQualifiedName(GmailApi::class.java.name)
                .should()
                .callMethod(HttpTransport::class.java, "postJson", String::class.java, String::class.java, String::class.java)
                .check(classes)

            val gmailApi = mainSources().single { it.name == "GmailApi.kt" }.readText()
            Regex("""http\.postJson\(""").findAll(gmailApi).count() shouldBe 1
            Regex("/gmail/v1/users/me/messages/\\$\\w+/modify").findAll(gmailApi).count() shouldBe 1
        }

        test("the default base URLs are the real Google hosts") {
            ConnectorConfig.DEFAULT_GMAIL_BASE_URL shouldBe "https://gmail.googleapis.com"
            ConnectorConfig.DEFAULT_OAUTH_BASE_URL shouldBe "https://oauth2.googleapis.com"
        }
    }

    private fun mainSources(): List<File> =
        File("src/main/kotlin").walkTopDown().filter { it.extension == "kt" }.toList().also { check(it.isNotEmpty()) }

    private companion object {
        val HOST_LITERAL = Regex("""https?://([A-Za-z0-9.-]+)""")
    }
}

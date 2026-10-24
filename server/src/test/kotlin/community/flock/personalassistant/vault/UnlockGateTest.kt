package community.flock.personalassistant.vault

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.nio.file.Files
import java.nio.file.Path
import java.util.concurrent.TimeUnit

class UnlockGateTest : FunSpec() {
    private val dir: Path = Files.createTempDirectory("unlock-gate-test")
    private val static: Path = Files.createDirectories(dir.resolve("static")).also { Files.writeString(it.resolve("index.html"), "<html>unlock</html>") }
    private val http = HttpClient.newHttpClient()
    private val passphrase = "correct horse battery"

    private fun freePort() = ServerSocket(0).use { it.localPort }

    private fun vault() = Vault(dir.resolve("data/vault.sealed"), Files.createDirectories(dir.resolve("work")))

    /** Runs the gate until it opens the vault; [block] talks to it meanwhile. */
    private fun withGate(vault: Vault, block: (String) -> Unit): Thread {
        val port = freePort()
        val gate = Thread { UnlockGate(vault, InetSocketAddress("127.0.0.1", port), static, failureDelayMillis = 0).awaitUnlocked() }.apply { start() }
        val base = "http://127.0.0.1:$port"
        repeat(50) { if (runCatching { get("$base/vault/status") }.isFailure) Thread.sleep(100) }
        block(base)
        return gate
    }

    private fun get(url: String) = http.send(HttpRequest.newBuilder(URI(url)).build(), HttpResponse.BodyHandlers.ofString())

    private fun post(url: String, body: String) = http.send(HttpRequest.newBuilder(URI(url)).POST(HttpRequest.BodyPublishers.ofString(body)).build(), HttpResponse.BodyHandlers.ofString())

    init {
        test("the first start asks for a passphrase, and setting one opens an empty database") {
            val vault = vault()
            val gate = withGate(vault) { base ->
                get("$base/vault/status").body() shouldBe """{"state":"setup"}"""
                post("$base/vault/setup", "short").statusCode() shouldBe 400
                post("$base/vault/unlock", passphrase).statusCode() shouldBe 409
                post("$base/vault/setup", passphrase).statusCode() shouldBe 200
            }
            gate.join(TimeUnit.SECONDS.toMillis(10))

            gate.isAlive shouldBe false
            Files.exists(vault.workingDb) shouldBe true
            Files.size(vault.workingDb) shouldBe 0
        }

        test("a later start asks to unlock, refuses a wrong passphrase, and returns what was sealed") {
            val vault = vault()
            withGate(vault) { post("${it}/vault/setup", passphrase) }.join(10_000)
            Files.write(vault.workingDb, "rows".toByteArray())
            vault.seal()
            Files.delete(vault.workingDb)

            val reopened = vault()
            val gate = withGate(reopened) { base ->
                get("$base/vault/status").body() shouldBe """{"state":"locked"}"""
                post("$base/vault/unlock", "wrong wrong wrong").statusCode() shouldBe 401
                get("$base/sessions").statusCode() shouldBe 404
                post("$base/messages", "x").statusCode() shouldBe 503
                post("$base/vault/unlock", passphrase).statusCode() shouldBe 200
            }
            gate.join(TimeUnit.SECONDS.toMillis(10))

            Files.readString(reopened.workingDb) shouldBe "rows"
        }

        test("the client is served while sealed, and nothing outside its directory") {
            val vault = vault()
            val gate = withGate(vault) { base ->
                get("$base/").body() shouldBe "<html>unlock</html>"
                get("$base/index.html").statusCode() shouldBe 200
                get("$base/%2e%2e/%2e%2e/etc/passwd").statusCode() shouldBe 404
                post("$base/vault/setup", passphrase)
            }
            gate.join(TimeUnit.SECONDS.toMillis(10))
        }

        test("sealing writes only when the database changed") {
            val vault = vault()
            withGate(vault) { post("$it/vault/setup", passphrase) }.join(10_000)
            val sealed = dir.resolve("data/vault.sealed")
            val before = Files.readAllBytes(sealed)

            vault.seal()
            Files.readAllBytes(sealed).contentEquals(before) shouldBe true

            Files.write(vault.workingDb, "more".toByteArray())
            vault.seal()
            Files.readAllBytes(sealed).contentEquals(before) shouldBe false
        }
    }
}

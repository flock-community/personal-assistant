package community.flock.personalassistant.vault

import com.sun.net.httpserver.HttpExchange
import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import java.nio.file.Files
import java.nio.file.Path
import java.util.concurrent.CountDownLatch

/**
 * What answers while the vault is sealed, before the backend and its database exist: the client, so the user can
 * type the passphrase, and /vault/status, /vault/setup and /vault/unlock. Everything else says "locked".
 * The passphrase is the request body, as text. It stops listening once the vault is open, and the backend takes the port.
 */
class UnlockGate(
    private val vault: Vault,
    private val address: InetSocketAddress,
    private val staticDir: Path?,
    private val failureDelayMillis: Long = 1000,
) {
    private val opened = CountDownLatch(1)

    fun awaitUnlocked() {
        val server = HttpServer.create(address, 0)
        server.createContext("/") { exchange -> exchange.use { handle(it) } }
        server.start()
        opened.await()
        server.stop(1)
    }

    private fun handle(exchange: HttpExchange) {
        val path = exchange.requestURI.path
        val get = exchange.requestMethod == "GET"
        when {
            get && path == "/vault/status" -> respond(exchange, 200, JSON, """{"state":"${if (vault.needsSetup) "setup" else "locked"}"}""")
            exchange.requestMethod == "POST" && path == "/vault/setup" -> {
                val passphrase = passphraseOf(exchange)
                when {
                    !vault.needsSetup -> respond(exchange, 409, JSON, """{"code":"already-set-up"}""")
                    passphrase.size < MIN_PASSPHRASE -> respond(exchange, 400, JSON, """{"code":"too-short"}""")
                    else -> open(exchange) { vault.setup(passphrase) }
                }
                passphrase.fill('\u0000')
            }
            exchange.requestMethod == "POST" && path == "/vault/unlock" -> {
                val passphrase = passphraseOf(exchange)
                if (vault.needsSetup) respond(exchange, 409, JSON, """{"code":"not-set-up"}""") else open(exchange) { vault.unlock(passphrase) }
                passphrase.fill('\u0000')
            }
            get -> serveStatic(exchange, path)
            else -> respond(exchange, 503, JSON, """{"code":"locked"}""")
        }
    }

    // One attempt at a time, and a pause after a wrong one: the key derivation is slow already, this keeps a guesser slow.
    @Synchronized
    private fun open(exchange: HttpExchange, action: () -> Unit) {
        try {
            action()
        } catch (e: WrongPassphrase) {
            Thread.sleep(failureDelayMillis)
            respond(exchange, 401, JSON, """{"code":"wrong-passphrase"}""")
            return
        }
        respond(exchange, 200, JSON, """{"state":"unlocked"}""")
        opened.countDown()
    }

    private fun serveStatic(exchange: HttpExchange, path: String) {
        val root = staticDir?.toAbsolutePath()?.normalize()
        val file = root?.resolve(path.trimStart('/').ifEmpty { "index.html" })?.normalize()
        if (root == null || file == null || !file.startsWith(root) || !Files.isRegularFile(file)) {
            respond(exchange, 404, JSON, """{"code":"locked"}""")
            return
        }
        val type = CONTENT_TYPES[file.fileName.toString().substringAfterLast('.', "")] ?: "application/octet-stream"
        respond(exchange, 200, type, Files.readAllBytes(file))
    }

    private fun passphraseOf(exchange: HttpExchange): CharArray = String(exchange.requestBody.readNBytes(MAX_BODY), Charsets.UTF_8).toCharArray()

    private fun respond(exchange: HttpExchange, status: Int, type: String, body: String) = respond(exchange, status, type, body.toByteArray())

    private fun respond(exchange: HttpExchange, status: Int, type: String, body: ByteArray) {
        exchange.responseHeaders.add("Content-Type", type)
        exchange.responseHeaders.add("Cache-Control", "no-store")
        exchange.sendResponseHeaders(status, body.size.toLong())
        exchange.responseBody.write(body)
    }

    companion object {
        const val MIN_PASSPHRASE = 12
        private const val MAX_BODY = 4096
        private const val JSON = "application/json"
        private val CONTENT_TYPES = mapOf(
            "html" to "text/html; charset=utf-8", "js" to "text/javascript", "css" to "text/css", "json" to JSON,
            "webmanifest" to "application/manifest+json", "svg" to "image/svg+xml", "png" to "image/png", "webp" to "image/webp",
            "ico" to "image/x-icon", "woff2" to "font/woff2", "woff" to "font/woff", "ttf" to "font/ttf", "map" to JSON, "txt" to "text/plain",
        )
    }
}

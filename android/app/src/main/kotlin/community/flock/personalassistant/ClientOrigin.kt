package community.flock.personalassistant

import java.net.URI

/**
 * The origin of the client: the address of the assistant, which serves the client and its API from one origin
 * (`vite preview` behind `tailscale serve`, ADR 0029). Only pages of that origin show in the app's window and see its
 * bridge (ADR 0044); a link anywhere else opens in the browser.
 */
object ClientOrigin {
    fun matches(address: String, url: String): Boolean {
        val client = origin(address) ?: return false
        return origin(url) == client
    }

    private fun origin(url: String): Triple<String, String, Int>? {
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return null
        val scheme = uri.scheme?.lowercase() ?: return null
        val host = uri.host?.lowercase()?.takeIf { it.isNotEmpty() } ?: return null
        val port = when {
            uri.port != -1 -> uri.port
            scheme == "https" -> 443
            scheme == "http" -> 80
            else -> return null
        }
        return Triple(scheme, host, port)
    }
}

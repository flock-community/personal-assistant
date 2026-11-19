package community.flock.personalassistant

/**
 * Whether the client is on screen, from what the WebView reports of a page load (ADR 0044). The WebView reports the
 * network's failure to fetch the page even when the service worker answered with the cached shell (ADR 0010), so a
 * failed fetch is no proof: the page counts as failed only when, once it finished, it holds no shell.
 */
class ClientPage {
    /** The last load ended without the client: the screen shows Unreachable, and the app tries again later. */
    var failed = false
        private set

    /** The WebView reported a failed fetch of the page that is loading. */
    private var fetchFailed = false

    fun started() {
        fetchFailed = false
    }

    /** The fetch of the page failed, or `tailscale serve` answered that the client's server is down. */
    fun fetchFailed() {
        fetchFailed = true
    }

    /**
     * The page finished. True: the fetch had failed, so ask the page whether it holds the client's shell, and tell
     * [shell]. False: the client is there.
     */
    fun finished(): Boolean {
        if (!fetchFailed) {
            failed = false
            return false
        }
        fetchFailed = false
        return true
    }

    /** What the finished page holds: the client's shell, from the service worker's cache, or the WebView's error page. */
    fun shell(present: Boolean) {
        failed = !present
    }
}

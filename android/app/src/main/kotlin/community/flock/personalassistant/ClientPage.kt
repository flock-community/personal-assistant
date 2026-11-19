package community.flock.personalassistant

/**
 * Whether the client is on screen, from what the WebView reports of a page load (ADR 0044). The WebView reports the
 * network's failure to fetch the page even when the service worker answered with the cached shell (ADR 0010), so a
 * failed fetch is no proof: the page counts as failed only when, once it finished, it holds no shell.
 *
 * Nor is a page that loaded proof of the client: a wrong address can answer with another site, or `tailscale serve`
 * with a page of its own. The client is there once it said hello over the bridge ([heard]); until then the app shows
 * Connecting, and Unreachable when no hello came in time ([timedOut]).
 */
class ClientPage {
    /** The last load ended without the client: the screen shows Unreachable, and the app tries again later. */
    var failed = false
        private set

    /** The client said hello from this address: a page of another site never does. */
    var arrived = false
        private set

    /** Neither the client nor a failure yet: the screen shows Connecting. */
    val connecting: Boolean
        get() = !arrived && !failed

    /** The address the page loads from: another one has not shown the client yet. */
    private var address: String? = null

    /** The WebView reported a failed fetch of the page that is loading. */
    private var fetchFailed = false

    /** The app loads the client from [address]. A reload keeps what the address showed; a new address starts over. */
    fun loading(address: String) {
        if (address == this.address) return
        this.address = address
        arrived = false
        failed = false
    }

    fun started() {
        fetchFailed = false
    }

    /** The fetch of the page failed, or `tailscale serve` answered that the client's server is down. */
    fun fetchFailed() {
        fetchFailed = true
    }

    /**
     * The page finished. True: the fetch had failed, so ask the page whether it holds the client's shell, and tell
     * [shell]. False: a page came; it is the client once it said hello.
     */
    fun finished(): Boolean {
        if (!fetchFailed) {
            if (arrived) failed = false
            return false
        }
        fetchFailed = false
        return true
    }

    /**
     * What the finished page holds: the client's shell, from the service worker's cache, or the WebView's error page.
     * The shell's client says hello like one from the network.
     */
    fun shell(present: Boolean) {
        if (!present) failed = true
    }

    /** The client posted to the bridge: it is on screen. */
    fun heard() {
        arrived = true
        failed = false
    }

    /** No hello came in time: the address does not answer, or not with the client. */
    fun timedOut() {
        if (!arrived) failed = true
    }
}

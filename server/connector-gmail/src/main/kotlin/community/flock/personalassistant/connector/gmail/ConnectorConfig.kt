package community.flock.personalassistant.connector.gmail

import java.net.URI

// Values come from the environment. Whoever starts the process loads them from the git-ignored .env file.
data class ConnectorConfig(
    val clientId: String,
    val clientSecret: String,
    val refreshToken: String,
    val gmailBaseUrl: String = DEFAULT_GMAIL_BASE_URL,
    val oauthBaseUrl: String = DEFAULT_OAUTH_BASE_URL,
) {
    init {
        requireSecure(gmailBaseUrl, "GMAIL_API_BASE_URL")
        requireSecure(oauthBaseUrl, "GMAIL_OAUTH_BASE_URL")
    }

    val tokenUrl: String get() = "${oauthBaseUrl.trimEnd('/')}/token"

    companion object {
        const val DEFAULT_GMAIL_BASE_URL = "https://gmail.googleapis.com"
        const val DEFAULT_OAUTH_BASE_URL = "https://oauth2.googleapis.com"

        val REQUIRED_FOR_SERVER = listOf("GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET", "GMAIL_REFRESH_TOKEN")
        val REQUIRED_FOR_CONSENT = listOf("GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET")

        // Plain http is for the fakes of tests and the demo, so it is accepted only for this machine.
        private fun requireSecure(
            url: String,
            variable: String,
        ) {
            val uri = runCatching { URI(url) }.getOrNull()
            val local = uri?.host in setOf("127.0.0.1", "localhost")
            require(uri?.scheme == "https" || (uri?.scheme == "http" && local)) {
                "$variable must be an https URL, or http only for 127.0.0.1 or localhost"
            }
        }

        // Names only: a missing value is reported by name, never echoed.
        fun missing(
            env: Map<String, String>,
            names: List<String>,
        ): List<String> = names.filter { env[it].isNullOrBlank() }

        fun fromEnv(env: Map<String, String>): ConnectorConfig =
            ConnectorConfig(
                clientId = env.getValue("GMAIL_CLIENT_ID"),
                clientSecret = env.getValue("GMAIL_CLIENT_SECRET"),
                refreshToken = env["GMAIL_REFRESH_TOKEN"].orEmpty(),
                gmailBaseUrl = env["GMAIL_API_BASE_URL"]?.takeIf { it.isNotBlank() } ?: DEFAULT_GMAIL_BASE_URL,
                oauthBaseUrl = env["GMAIL_OAUTH_BASE_URL"]?.takeIf { it.isNotBlank() } ?: DEFAULT_OAUTH_BASE_URL,
            )
    }
}

package community.flock.personalassistant.connector.gmail

import kotlin.system.exitProcess

// Prints the refresh token for the user to paste into .env as GMAIL_REFRESH_TOKEN. Writes no files.
fun main() {
    val env = System.getenv()
    val missing = ConnectorConfig.missing(env, ConnectorConfig.REQUIRED_FOR_CONSENT)
    if (missing.isNotEmpty()) {
        System.err.println("missing environment variables: ${missing.joinToString()}")
        System.err.println("Load your .env first: set -a; source .env; set +a")
        exitProcess(2)
    }
    val refreshToken =
        Consent(configOrExit(env), HttpTransport()).run { url ->
            println("Open this URL in your browser and grant access to read your mail and change its labels:\n\n$url\n\nWaiting for the redirect...")
        }
    println("\nAdd this line to your .env file:\n\nGMAIL_REFRESH_TOKEN=$refreshToken")
}

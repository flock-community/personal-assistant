package community.flock.personalassistant.adapter.outbound.connector.gmail

import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import org.springframework.core.env.Environment
import java.io.File

/**
 * The Gmail Connector exists only when `connectors.gmail.enabled` is true (ADR 0021: off by default). Then the
 * credentials and the Connector distribution must be there, or the backend does not start.
 */
@Configuration
@ConditionalOnProperty("connectors.gmail.enabled", havingValue = "true")
class GmailConnectorConfiguration {
    @Bean
    fun gmailConnectorProcess(environment: Environment): ConnectorProcess {
        val command = File(environment.getProperty("connectors.gmail.command").orEmpty())
        check(command.isFile) {
            "connectors.gmail.enabled is true, but the Connector is not installed at ${command.path}. Run :connector-gmail:installDist."
        }
        val credentials = CREDENTIALS.associate { (property, variable) -> variable to environment.getProperty(property).orEmpty() }
        val blank = CREDENTIALS.filter { (_, variable) -> credentials.getValue(variable).isBlank() }.map { it.second }
        check(blank.isEmpty()) { "connectors.gmail.enabled is true, but ${blank.joinToString(", ")} is not set. See .env.example." }
        val urls = URLS.mapNotNull { (property, variable) -> environment.getProperty(property)?.takeIf { it.isNotBlank() }?.let { variable to it } }
        // The start script needs a JVM and a PATH for uname and sed. Nothing else of this process's environment goes along.
        val runtime = mapOf("JAVA_HOME" to System.getProperty("java.home"), "PATH" to "/usr/bin:/bin")
        return ConnectorProcess(listOf(command.absolutePath), runtime + credentials + urls)
    }

    @Bean
    fun gmailConnector(process: ConnectorProcess) = GmailConnector(process)

    private companion object {
        val CREDENTIALS =
            listOf(
                "connectors.gmail.client-id" to "GMAIL_CLIENT_ID",
                "connectors.gmail.client-secret" to "GMAIL_CLIENT_SECRET",
                "connectors.gmail.refresh-token" to "GMAIL_REFRESH_TOKEN",
            )
        val URLS =
            listOf(
                "connectors.gmail.api-url" to "GMAIL_API_BASE_URL",
                "connectors.gmail.oauth-url" to "GMAIL_OAUTH_BASE_URL",
            )
    }
}

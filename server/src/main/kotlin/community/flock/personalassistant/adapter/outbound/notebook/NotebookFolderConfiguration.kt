package community.flock.personalassistant.adapter.outbound.notebook

import community.flock.personalassistant.application.port.outbound.NotebookFolder
import org.springframework.boot.context.properties.ConfigurationProperties
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import java.nio.file.Path

/** The folder the Notebook is kept in (ADR 0025). A blank path turns the Notebook off. */
@ConfigurationProperties("notebook")
data class NotebookProperties(
    val path: String = "",
)

@Configuration
@EnableConfigurationProperties(NotebookProperties::class)
class NotebookFolderConfiguration {
    @Bean
    fun notebookFolder(properties: NotebookProperties): NotebookFolder? =
        properties.path.trim().takeIf { it.isNotEmpty() }?.let { NotebookDirectory(expandHome(it)) }

    private fun expandHome(path: String): Path =
        if (path == "~" || path.startsWith("~/")) Path.of(System.getProperty("user.home"), path.drop(1).trimStart('/')) else Path.of(path)
}

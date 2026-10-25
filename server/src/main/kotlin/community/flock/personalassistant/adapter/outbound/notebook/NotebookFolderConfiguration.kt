package community.flock.personalassistant.adapter.outbound.notebook

import community.flock.personalassistant.application.port.outbound.NotebookFolder
import org.springframework.boot.context.properties.ConfigurationProperties
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import java.nio.file.Path

/** Where the Notebook export goes (ADR 0023). A blank path turns the export off. */
@ConfigurationProperties("notebook.export")
data class NotebookExportProperties(
    val path: String = "",
)

@Configuration
@EnableConfigurationProperties(NotebookExportProperties::class)
class NotebookFolderConfiguration {
    @Bean
    fun notebookFolder(properties: NotebookExportProperties): NotebookFolder? =
        properties.path.trim().takeIf { it.isNotEmpty() }?.let { NotebookDirectory(expandHome(it)) }

    private fun expandHome(path: String): Path =
        if (path == "~" || path.startsWith("~/")) Path.of(System.getProperty("user.home"), path.drop(1).trimStart('/')) else Path.of(path)
}

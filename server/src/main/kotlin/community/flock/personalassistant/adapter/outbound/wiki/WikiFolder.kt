package community.flock.personalassistant.adapter.outbound.wiki

import org.springframework.beans.factory.annotation.Value
import org.springframework.stereotype.Component
import org.yaml.snakeyaml.DumperOptions
import org.yaml.snakeyaml.Yaml
import org.yaml.snakeyaml.error.YAMLException
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant

/** One concept document of the wiki (OKF v0.1): YAML frontmatter with a `type`, then a Markdown body. */
data class WikiEntry(
    val path: String,
    val type: String,
    val title: String,
    val description: String?,
    val body: String,
)

/** One line of the wiki's index.md: an entry without its body. */
data class WikiListing(
    val path: String,
    val type: String,
    val title: String,
    val description: String?,
)

/**
 * The Wiki: a folder of OKF concept documents that Obsidian opens as a vault (ADR 0019).
 * wiki.root names the folder. It can be an existing vault. A missing folder is created.
 */
@Component
class WikiFolder(@Value("\${wiki.root}") root: Path) {
    private val root = root.toAbsolutePath().normalize()
    private val yaml = Yaml(DumperOptions().apply { defaultFlowStyle = DumperOptions.FlowStyle.BLOCK })

    init {
        Files.createDirectories(root)
    }

    /** Writes [entry], keeping the frontmatter keys the user added (OKF), then rewrites index.md and adds a line to log.md. */
    @Synchronized
    fun write(entry: WikiEntry, at: Instant) {
        require(entry.type.isNotBlank()) { "Wiki entry has no type: ${entry.path}" }
        val file = file(entry.path)
        Files.createDirectories(file.parent)
        val action = if (Files.exists(file)) "Update" else "Create"
        val added = if (Files.exists(file)) frontmatter(Files.readString(file))?.first.orEmpty() - OWN_KEYS else emptyMap()
        val frontmatter =
            buildMap {
                put("type", entry.type)
                put("title", entry.title)
                entry.description?.let { put("description", it) }
                put("timestamp", at.toString())
                putAll(added)
            }
        Files.writeString(file, "---\n${yaml.dump(frontmatter)}---\n${entry.body}")
        writeIndex()
        appendLog("* **$action** ${link(entry.title, entry.path)}", at)
    }

    /** The entry at [path], or null when the file there has no frontmatter with a `type`: then it is not a concept document (OKF). */
    fun read(path: String): WikiEntry? {
        val file = file(path)
        if (!Files.isRegularFile(file)) return null
        val (frontmatter, body) = frontmatter(Files.readString(file)) ?: return null
        return WikiEntry(
            path = path,
            type = frontmatter["type"]?.toString()?.takeIf { it.isNotBlank() } ?: return null,
            // OKF: without a title, the file name is the title.
            title = frontmatter["title"]?.toString() ?: file.fileName.toString().removeSuffix(".md"),
            description = frontmatter["description"]?.toString(),
            body = body,
        )
    }

    /** The index lines that hold every word of [query], ignoring case. Searches index.md only, never the bodies. */
    fun search(query: String): List<WikiListing> {
        val index = root.resolve("index.md")
        val words = query.lowercase().split(Regex("""\s+""")).filter { it.isNotEmpty() }
        if (words.isEmpty() || !Files.isRegularFile(index)) return emptyList()
        var type = ""
        return Files.readAllLines(index)
            .mapNotNull { line ->
                if (line.startsWith("# ")) type = line.removePrefix("# ")
                val (title, path, description) = LISTING.matchEntire(line)?.destructured ?: return@mapNotNull null
                WikiListing(path.replace("%20", " "), type, title, description.ifEmpty { null })
            }.filter { listing ->
                val text = "${listing.type} ${listing.title} ${listing.description.orEmpty()}".lowercase()
                words.all { it in text }
            }
    }

    // OKF index.md: no frontmatter, a section per type, one line per entry with its description.
    // Rebuilt from the files, so an entry the user added or edited in Obsidian is listed from the next write on.
    private fun writeIndex() {
        val sections =
            entries().groupBy { it.type }.toSortedMap().map { (type, entries) ->
                "# $type\n\n" +
                    entries.sortedBy { it.title.lowercase() }.joinToString("") { entry ->
                        val description = entry.description?.let { " - ${it.replace('\n', ' ')}" }.orEmpty()
                        "* ${link(entry.title, entry.path)}$description\n"
                    }
            }
        Files.writeString(root.resolve("index.md"), sections.joinToString("\n"))
    }

    // OKF log.md: entries under an ISO date heading, the most recent first.
    private fun appendLog(line: String, at: Instant) {
        val file = root.resolve("log.md")
        val log = if (Files.exists(file)) Files.readString(file) else ""
        val heading = "## ${at.toString().take(10)}\n\n"
        val updated = if (log.startsWith(heading)) "$heading$line\n${log.removePrefix(heading)}" else "$heading$line\n\n$log".trimEnd() + "\n"
        Files.writeString(file, updated)
    }

    // A bundle-relative link (OKF); Obsidian resolves a leading / from the vault root.
    private fun link(title: String, path: String) = "[$title](/${path.replace(" ", "%20")})"

    // Obsidian keeps its settings in .obsidian; hidden folders hold no entries.
    private fun entries(): List<WikiEntry> =
        Files.walk(root)
            .use { files -> files.filter { Files.isRegularFile(it) }.map { root.relativize(it) }.toList() }
            .filter { path -> path.fileName.toString().let { it.endsWith(".md") && it.lowercase() !in RESERVED } }
            .filter { path -> path.none { it.toString().startsWith(".") } }
            .mapNotNull { read(it.joinToString("/")) }

    // The path comes from outside the server: it must stay under the root and name a concept document.
    // The reserved names compare without case: the default macOS file system treats Index.md as index.md.
    private fun file(path: String): Path {
        val file = root.resolve(path).normalize()
        require(file.startsWith(root) && file != root) { "Wiki path leaves the root: $path" }
        require(file.fileName.toString().endsWith(".md")) { "Wiki path is not Markdown: $path" }
        require(file.fileName.toString().lowercase() !in RESERVED) { "Wiki path is reserved: $path" }
        return file
    }

    // The frontmatter and the body, or null when the frontmatter is no YAML map. A user can break a file in Obsidian.
    private fun frontmatter(text: String): Pair<Map<String, Any?>, String>? {
        val lines = text.lines()
        val close = lines.drop(1).indexOf("---") + 1
        if (lines.first() != "---" || close == 0) return null
        val frontmatter =
            try {
                yaml.load<Any?>(lines.subList(1, close).joinToString("\n"))
            } catch (e: YAMLException) {
                return null
            }
        if (frontmatter !is Map<*, *>) return null
        return frontmatter.mapKeys { it.key.toString() } to lines.drop(close + 1).joinToString("\n")
    }

    private companion object {
        val RESERVED = setOf("index.md", "log.md")
        val OWN_KEYS = setOf("type", "title", "description", "timestamp")
        val LISTING = Regex("""\* \[(.+)]\(/(.+\.md)\)(?: - (.*))?""")
    }
}

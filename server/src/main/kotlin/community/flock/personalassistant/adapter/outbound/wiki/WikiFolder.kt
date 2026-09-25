package community.flock.personalassistant.adapter.outbound.wiki

import org.springframework.beans.factory.annotation.Value
import org.springframework.stereotype.Component
import org.yaml.snakeyaml.DumperOptions
import org.yaml.snakeyaml.Yaml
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
 * A folder of OKF concept documents that Obsidian opens as a vault (ADR 0019).
 * wiki.root links an existing folder; a missing root is created.
 */
@Component
class WikiFolder(@Value("\${wiki.root}") root: Path) {
    private val root = root.toAbsolutePath().normalize()
    private val yaml = Yaml(DumperOptions().apply { defaultFlowStyle = DumperOptions.FlowStyle.BLOCK })

    init {
        Files.createDirectories(root)
    }

    fun write(entry: WikiEntry, at: Instant) {
        val file = concept(entry.path)
        Files.createDirectories(file.parent)
        val action = if (Files.exists(file)) "Update" else "Create"
        val frontmatter =
            buildMap {
                put("type", entry.type)
                put("title", entry.title)
                entry.description?.let { put("description", it) }
                put("timestamp", at.toString())
            }
        Files.writeString(file, "---\n${yaml.dump(frontmatter)}---\n${entry.body}")
        index()
        log("* **$action** ${link(entry.title, entry.path)}", at)
    }

    /** The entry at [path], or null when no file there has frontmatter with a `type` (OKF: then it is no concept). */
    fun read(path: String): WikiEntry? {
        val file = concept(path)
        if (!Files.isRegularFile(file)) return null
        val (frontmatter, body) = split(Files.readString(file))
        return WikiEntry(
            path = path,
            type = frontmatter["type"]?.toString() ?: return null,
            // OKF: without a title, the file name is the title.
            title = frontmatter["title"]?.toString() ?: file.fileName.toString().removeSuffix(".md"),
            description = frontmatter["description"]?.toString(),
            body = body,
        )
    }

    /** The index lines that hold every word of [query], ignoring case. Searches index.md only, never the bodies. */
    fun search(query: String): List<WikiListing> {
        val index = root.resolve("index.md")
        if (!Files.isRegularFile(index)) return emptyList()
        val words = query.lowercase().split(Regex("""\s+""")).filter { it.isNotEmpty() }
        var type = ""
        return Files.readAllLines(index).mapNotNull { line ->
            if (line.startsWith("# ")) type = line.removePrefix("# ")
            val (title, path, description) = LISTING.matchEntire(line)?.destructured ?: return@mapNotNull null
            WikiListing(path.replace("%20", " "), type, title, description.ifEmpty { null })
        }.filter { listing -> "${listing.type} ${listing.title} ${listing.description.orEmpty()}".lowercase().let { text -> words.all { it in text } } }
    }

    // OKF index.md: no frontmatter, a section per type, one line per entry with its description.
    // Rebuilt from the files, so an entry the user added or edited in Obsidian is listed from the next write on.
    private fun index() {
        val sections =
            entries().groupBy { it.type }.toSortedMap().map { (type, entries) ->
                "# $type\n\n" +
                    entries.sortedBy { it.title.lowercase() }.joinToString("") { entry ->
                        "* ${link(entry.title, entry.path)}${entry.description?.let { " - $it" }.orEmpty()}\n"
                    }
            }
        Files.writeString(root.resolve("index.md"), sections.joinToString("\n"))
    }

    // OKF log.md: entries under an ISO date heading, the most recent first.
    private fun log(line: String, at: Instant) {
        val file = root.resolve("log.md")
        val log = if (Files.exists(file)) Files.readString(file) else ""
        val heading = "## ${at.toString().take(10)}\n\n"
        Files.writeString(file, if (log.startsWith(heading)) heading + "$line\n" + log.removePrefix(heading) else "$heading$line\n\n$log".trimEnd() + "\n")
    }

    // A bundle-relative link (OKF); Obsidian resolves a leading / from the vault root.
    private fun link(title: String, path: String) = "[$title](/${path.replace(" ", "%20")})"

    // Obsidian keeps its settings in .obsidian; hidden folders hold no entries.
    private fun entries(): List<WikiEntry> =
        Files.walk(root).use { files ->
            files.filter { Files.isRegularFile(it) }.map { root.relativize(it) }.toList()
        }.filter { path -> path.fileName.toString().endsWith(".md") && path.fileName.toString() !in RESERVED && path.none { it.toString().startsWith(".") } }
            .mapNotNull { read(it.joinToString("/")) }

    // The path comes from outside the server: it must stay under the root and name a concept document.
    private fun concept(path: String): Path {
        val file = root.resolve(path).normalize()
        require(file.startsWith(root) && file != root) { "Wiki path leaves the root: $path" }
        require(file.fileName.toString().endsWith(".md")) { "Wiki path is not Markdown: $path" }
        require(file.fileName.toString() !in RESERVED) { "Wiki path is reserved: $path" }
        return file
    }

    private fun split(text: String): Pair<Map<String, Any?>, String> {
        val lines = text.lines()
        val close = lines.drop(1).indexOf("---") + 1
        if (lines.first() != "---" || close == 0) return emptyMap<String, Any?>() to text
        val frontmatter = yaml.load<Map<String, Any?>>(lines.subList(1, close).joinToString("\n")).orEmpty()
        return frontmatter to lines.drop(close + 1).joinToString("\n")
    }

    private companion object {
        val RESERVED = setOf("index.md", "log.md")
        val LISTING = Regex("""\* \[(.+)]\(/(.+\.md)\)(?: - (.*))?""")
    }
}

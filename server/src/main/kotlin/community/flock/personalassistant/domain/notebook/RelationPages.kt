package community.flock.personalassistant.domain.notebook

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Relation
import community.flock.personalassistant.domain.model.linkedRelations
import community.flock.personalassistant.domain.model.relations
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * The Notebook's Relation pages (ADR 0008): one page for each group of Relations the user linked (ADR 0007), with the
 * Facts about any of them. A template over Facts; no model writes it. Only asserted and confirmed Facts render.
 */
object RelationPages {
    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)

    fun render(relations: List<Relation>, facts: List<Fact>): String {
        if (relations.isEmpty()) return ""
        val shown = facts.filter { it.provenance != Provenance.INFERRED }.sortedBy { it.validFrom }
        val groups = relations.map { linkedRelations(setOf(it.id), facts) }.distinct()
        return buildString {
            append("# Relations\n")
            groups.map { group -> relations.filter { it.id in group }.sortedBy { it.name.lowercase() } }.sortedBy { it.first().name.lowercase() }.forEach { group ->
                // A name is written by the model; a line break in it would end the heading.
                append("\n## ${group.joinToString(" · ") { it.name.replace(Regex("\\s+"), " ") }}\n\n")
                shown.filter { fact -> fact.relations.any { id -> group.any { it.id == id } } }.forEach { fact ->
                    append("- ${DAY.format(fact.validFrom)}: ${fact.statement}")
                    fact.validTo?.let { append(" (superseded ${DAY.format(it)})") }
                    append("\n")
                }
            }
        }
    }
}

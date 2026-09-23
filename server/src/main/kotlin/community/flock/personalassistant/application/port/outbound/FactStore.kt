package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Fact
import java.util.UUID

interface FactStore {
    fun save(fact: Fact)
    fun findById(id: UUID): Fact?
    fun searchByKeyword(query: String): List<Fact>
    fun nearest(embedding: FloatArray, limit: Int): List<Fact>
    fun erase(id: UUID)
}

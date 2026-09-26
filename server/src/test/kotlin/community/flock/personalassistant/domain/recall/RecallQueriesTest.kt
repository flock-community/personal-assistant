package community.flock.personalassistant.domain.recall

import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import java.time.Instant

class RecallQueriesTest : FunSpec({
    val at = Instant.parse("2026-09-24T10:00:00Z")

    fun user(text: String) = UserMessage(MessageId.mint(), at, text)
    fun reply(text: String) = AssistantMessage(MessageId.mint(), at, text, emptyList(), emptyList())

    fun batchOf(vararg text: String) = text.map(::user)

    test("the window is the last N user turns, oldest first") {
        val turns: List<Message> = listOf(user("t1"), user("t2"), user("t3"), user("t4"), user("t5"))
        recallQueries(turns, batchOf("current"), windowTurns = 3) shouldContainExactly listOf("current", "t3\nt4\nt5")
    }

    test("fewer user turns than the window use all of them") {
        val turns: List<Message> = listOf(user("t1"), user("t2"))
        recallQueries(turns, batchOf("current"), windowTurns = 4) shouldContainExactly listOf("current", "t1\nt2")
    }

    test("the assistant's replies are not part of the window") {
        val turns: List<Message> = listOf(user("t1"), reply("a1"), user("t2"), reply("a2"))
        recallQueries(turns, batchOf("current"), windowTurns = 4) shouldContainExactly listOf("current", "t1\nt2")
    }

    test("a Message that is also in the batch is excluded from the window") {
        val batch = batchOf("current")
        val earlierChunkOfBatch = batch[0].copy(text = "current, chunked")
        val turns: List<Message> = listOf(user("t1"), earlierChunkOfBatch)
        recallQueries(turns, batch, windowTurns = 4) shouldContainExactly listOf("current", "t1")
    }

    test("the batch query joins every batch Message, in order") {
        recallQueries(emptyList(), batchOf("first", "second"), windowTurns = 4) shouldContainExactly listOf("first\nsecond", "")
    }
})

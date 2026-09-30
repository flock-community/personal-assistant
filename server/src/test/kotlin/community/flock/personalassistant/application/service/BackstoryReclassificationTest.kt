package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.BackstoryClassifier
import community.flock.personalassistant.domain.extraction.ExtractedStatement
import community.flock.personalassistant.domain.extraction.ExtractionReply
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe

private class FakeBackstoryClassifier(private val result: (String) -> Boolean = { true }) : BackstoryClassifier {
    val calls = mutableListOf<String>()

    override fun classify(statement: String, temperature: Double?, topP: Double?, seed: Int?): Boolean {
        calls.add(statement)
        return result(statement)
    }
}

class BackstoryReclassificationTest : FunSpec({
    fun answer(vararg statements: ExtractedStatement) = ExtractionReply("thread", "intent", statements.toList(), emptyList(), emptyList())

    test("off: the answer is returned unchanged and the port is never called") {
        val classifier = FakeBackstoryClassifier()
        val original = answer(ExtractedStatement(0, "I bike to work.", backstory = true), ExtractedStatement(0, "I bought a canoe.", backstory = false))

        val result = BackstoryReclassification(classifier).apply(original, enabled = false)

        result shouldBe original
        classifier.calls.shouldBeEmpty()
    }

    test("on: the port is called once per non-blank Statement, and its answer replaces the mark") {
        val classifier = FakeBackstoryClassifier { text -> text == "I bike to work." }
        val original =
            answer(
                ExtractedStatement(0, "I bike to work.", backstory = false),
                ExtractedStatement(0, "I bought a canoe.", backstory = true),
                ExtractedStatement(0, "  ", backstory = true),
            )

        val result = BackstoryReclassification(classifier).apply(original, enabled = true)

        classifier.calls shouldContainExactly listOf("I bike to work.", "I bought a canoe.")
        result.statements.map { it.backstory } shouldContainExactly listOf(true, false, true)
    }

    test("on: a classifying call that throws falls back to Extraction's own mark for that Statement, not to a crash") {
        val classifier =
            object : BackstoryClassifier {
                override fun classify(statement: String, temperature: Double?, topP: Double?, seed: Int?): Boolean = error("malformed response")
            }
        val original = answer(ExtractedStatement(0, "I bike to work.", backstory = true))

        val result = BackstoryReclassification(classifier).apply(original, enabled = true)

        result.statements.single().backstory shouldBe true
    }
})

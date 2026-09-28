package community.flock.personalassistant.domain.extraction

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe

class BackstoryClassificationTest : FunSpec({
    fun reply(statements: List<ExtractedStatement>) = ExtractionReply("thread", "intent", statements, emptyList(), emptyList())

    test("each non-blank Statement's backstory mark comes from classify, replacing Extraction's own mark") {
        val statements =
            listOf(
                ExtractedStatement(0, "Teun is my closest friend.", backstory = false),
                ExtractedStatement(0, "Teun works as an electrician in Groningen.", backstory = true),
            )

        val reclassified = reply(statements).withBackstoryReclassified { it.text == "Teun is my closest friend." }

        reclassified.statements.map { it.backstory } shouldContainExactly listOf(true, false)
    }

    test("a blank-text Statement is left alone and classify is not called for it") {
        var calls = 0
        val statements = listOf(ExtractedStatement(0, "  ", backstory = true))

        val reclassified = reply(statements).withBackstoryReclassified { calls++; false }

        reclassified.statements shouldContainExactly statements
        calls shouldBe 0
    }

    test("classify runs once per non-blank Statement, in order") {
        var calls = 0
        val statements = listOf(ExtractedStatement(0, "one"), ExtractedStatement(0, "two"), ExtractedStatement(0, "three"))

        reply(statements).withBackstoryReclassified { calls++; true }

        calls shouldBe 3
    }
})

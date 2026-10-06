package community.flock.personalassistant.domain

import community.flock.personalassistant.domain.connector.ConnectorContent
import community.flock.personalassistant.domain.context.TokenCounter
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldEndWith
import io.kotest.matchers.string.shouldStartWith

class ConnectorContentTest : FunSpec({
    val chars = TokenCounter { it.length }

    test("a result within the limit is kept as it is") {
        ConnectorContent.capped("short", 5, chars) shouldBe "short"
    }

    test("a longer result is cut to the limit with a note, and keeps its closing marker") {
        val wrapped = ConnectorContent.wrap("gmail", "get_message", "x".repeat(2_000))

        val capped = ConnectorContent.capped(wrapped, 300, chars)

        chars.count(capped) shouldBe 300
        capped shouldStartWith "Result of gmail get_message."
        capped shouldEndWith "[Cut here: the result was longer than the limit for stored results.]\n</connector-data>"
    }

    test("a longer text without a marker is cut with the note only") {
        ConnectorContent.capped("y".repeat(500), 100, chars) shouldEndWith "[Cut here: the result was longer than the limit for stored results.]"
    }

    test("a note after the closing marker is kept and the markers stay balanced") {
        val note = "\nYou asked for 2 more call(s) in the same message. Only this one was handled."
        val wrapped = ConnectorContent.wrap("gmail", "get_message", "x".repeat(2_000)) + note

        val capped = ConnectorContent.capped(wrapped, 300, chars)

        chars.count(capped) shouldBe 300
        capped.split("<connector-data>").size shouldBe 2
        capped.split("</connector-data>").size shouldBe 2
        capped shouldEndWith "</connector-data>$note"
    }
})

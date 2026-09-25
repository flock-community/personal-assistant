package community.flock.personalassistant.domain.extraction

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class SessionTitleTest : FunSpec({
    fun reply(title: String) = ExtractionReply("thread", "intent", emptyList(), emptyList(), emptyList(), title = title)

    test("the first Extraction names the Session") {
        reply("  Choosing a bike ").nextTitle(previous = null) shouldBe "Choosing a bike"
    }

    test("a later Extraction does not rename it") {
        reply("Bike insurance").nextTitle(previous = "Choosing a bike") shouldBe "Choosing a bike"
    }

    test("a blank title leaves the Session unnamed, so the next Extraction can name it") {
        reply(" ").nextTitle(previous = null).shouldBeNull()
    }
})

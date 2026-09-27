package community.flock.personalassistant.adapter.outbound.persistence

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class FtsMatchQueryTest : FunSpec({
    test("each word becomes its own quoted, OR'd phrase") {
        toFtsMatchQuery("house move Amsterdam") shouldBe "\"house\" OR \"move\" OR \"Amsterdam\""
    }

    test("a possessive's trailing punctuation no longer folds into the word") {
        toFtsMatchQuery("knee's,") shouldBe "\"knee\" OR \"s\""
    }

    test("a token that is only punctuation contributes no phrase of its own") {
        toFtsMatchQuery("move - again ?") shouldBe "\"move\""
    }

    test("English stopwords are dropped") {
        toFtsMatchQuery("What did the physio say I should be doing?") shouldBe "\"physio\" OR \"say\""
    }

    test("Dutch stopwords are dropped") {
        toFtsMatchQuery("Ja, en het budget?") shouldBe "\"Ja\" OR \"budget\""
    }

    test("a query of only stopwords returns null, not an empty MATCH argument") {
        toFtsMatchQuery("What did we do?").shouldBeNull()
        toFtsMatchQuery("Wat is het?").shouldBeNull()
    }

    test("blank input returns null") {
        toFtsMatchQuery("").shouldBeNull()
        toFtsMatchQuery("   ").shouldBeNull()
        toFtsMatchQuery("? - !").shouldBeNull()
    }

    test("a reserved FTS5 keyword that is not a stopword is still quoted, not interpreted") {
        toFtsMatchQuery("NEAR") shouldBe "\"NEAR\""
    }

    test("an internal quote can never reach the MATCH argument, since a quote is not a letter or digit") {
        toFtsMatchQuery("\"quoted") shouldBe "\"quoted\""
    }

    test("a column filter's colon splits into two independent words") {
        toFtsMatchQuery("x:y") shouldBe "\"x\" OR \"y\""
    }
})

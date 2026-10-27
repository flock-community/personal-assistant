package community.flock.personalassistant.eval

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain

/** The scoring, threshold choice and state rendering of the router evaluations, on canned numbers, without the router. */
class LookupRouterScoringTest : FunSpec({
    val search = LookupCase("t1", "search-en", "Find the mail from Anouk.", true, tool = SEARCH_MESSAGES, queryTerms = listOf("Anouk"))
    val talk = LookupCase("t2", "smalltalk", "Tell me a joke.", false)

    test("a Lookup case needs P(yes) at or above the threshold; a miss is missed") {
        scoreRouter(search, 0.5, 0.5) shouldBe LookupOutcome.CORRECT
        scoreRouter(search, 0.49, 0.5) shouldBe LookupOutcome.MISSED
    }

    test("a no-Lookup case at or above the threshold is unneeded") {
        scoreRouter(talk, 0.5, 0.5) shouldBe LookupOutcome.UNNEEDED
        scoreRouter(talk, 0.1, 0.5) shouldBe LookupOutcome.CORRECT
    }

    test("the router tally never has wrong tool or wrong arguments and reuses the ADR 0021 bar") {
        val cases = (1..10).map { search.copy(id = "l$it") } + (1..40).map { talk.copy(id = "n$it") }
        val tallied = lookupTally(cases, { if (it.needsLookup) 0.9 else 0.1 }, 0.5)
        tallied shouldBe LookupTally(10, 40, 0, 0, 0, 0, 0)
        tallied.passesBar shouldBe true
        lookupTally(cases, { 0.9 }, 0.5).passesBar shouldBe false
    }

    test("the split is deterministic, covers every item once and keeps the class mix in both halves") {
        val items = (1..20).map { ThresholdSample("s%02d".format(it), it % 2 == 0, 0.5) }
        val (a, b) = splitHalves(items.reversed(), { it.id }, { it.positive })
        (a + b).map { it.id }.sorted() shouldBe items.map { it.id }
        a.count { it.positive } shouldBe 5
        b.count { it.positive } shouldBe 5
        splitHalves(items, { it.id }, { it.positive }) shouldBe (a to b)
    }

    test("chooseThreshold separates the classes when they separate") {
        val samples = listOf(ThresholdSample("a", true, 0.9), ThresholdSample("b", true, 0.2), ThresholdSample("c", false, 0.1), ThresholdSample("d", false, 0.05))
        chooseThreshold(samples) shouldBe 0.2
    }

    test("chooseThreshold prefers the value nearest 0.5 on a tie") {
        chooseThreshold(listOf(ThresholdSample("a", true, 0.9), ThresholdSample("b", false, 0.1))) shouldBe 0.5
    }

    test("percentile takes the nearest rank") {
        percentile(listOf(10.0, 20.0, 30.0, 40.0, 50.0), 0.5) shouldBe 30.0
        percentile(listOf(10.0, 20.0, 30.0, 40.0, 50.0), 0.95) shouldBe 40.0
    }

    test("parses the router answer") {
        parseRouterAnswer("""{"p_yes":0.25,"forward_ms":12.5,"total_ms":13.0,"weights_bytes":100,"peak_mlx_bytes":200}""") shouldBe RouterAnswer(0.25, 12.5, 13.0, 100, 200)
    }

    test("the state holds recalled Facts, earlier turns with tool calls, and the Message") {
        val case =
            LookupCase(
                "t3", "followup-search", "And the date?", true, tool = SEARCH_MESSAGES,
                turns = listOf(
                    LookupTurn("user", "Find the mail from Anouk."),
                    LookupTurn("assistant", "", listOf(LookupToolCall("c1", SEARCH_MESSAGES, """{"query":"Anouk"}"""))),
                    LookupTurn("tool", "[m_1] Moving day", toolCallId = "c1"),
                    LookupTurn("assistant", "Found one."),
                ),
                recalled = listOf("The user is moving in March."),
            )
        val state = renderRouterState(case)
        state shouldContain "- The user is moving in March."
        state shouldContain "User: Find the mail from Anouk."
        state shouldContain """Assistant called search_messages with {"query":"Anouk"}"""
        state shouldContain "Mailbox tool result: [m_1] Moving day"
        state shouldContain "Assistant: Found one."
        state.endsWith("Latest Message from the user: And the date?") shouldBe true
        renderRouterState(talk) shouldNotContain "Conversation so far"
    }
})

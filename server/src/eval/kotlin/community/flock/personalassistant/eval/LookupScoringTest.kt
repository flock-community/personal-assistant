package community.flock.personalassistant.eval

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue

/** The scoring of [LookupDecisionEvaluation] on canned model responses, and checks on the datasets, without the model. */
class LookupScoringTest : FunSpec({
    fun toolCallResponse(name: String, arguments: String) =
        """{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"$name","arguments":${JsonMapper().writeValueAsString(arguments)}}}]}}]}"""

    val textResponse = """{"choices":[{"message":{"role":"assistant","content":"Sure, let's think about the tone."}}]}"""

    val searchCase = LookupCase("t1", "search-en", "Find the mail from Anouk about the move.", true, tool = SEARCH_MESSAGES, queryTerms = listOf("Anouk", "move|verhuizing"))
    val openCase = LookupCase("t2", "get-message", "Open the first one.", true, tool = GET_MESSAGE, messageId = "m_4471")
    val talkCase = LookupCase("t3", "sparring-person", "Help me think about tone for Anouk.", false)

    test("parses a tool call whose arguments are a JSON string") {
        parseDecision(toolCallResponse("search_messages", """{"query":"Anouk move"}""")) shouldBe ModelDecision(SEARCH_MESSAGES, query = "Anouk move")
    }

    test("parses a tool call whose arguments are an object") {
        val body = """{"choices":[{"message":{"tool_calls":[{"function":{"name":"get_message","arguments":{"id":"m_1"}}}]}}]}"""
        parseDecision(body) shouldBe ModelDecision(GET_MESSAGE, id = "m_1")
    }

    test("a reply without tool calls is no decision") {
        parseDecision(textResponse) shouldBe ModelDecision(null)
    }

    test("correct search, with a term in either spelling and any case") {
        score(searchCase, parseDecision(toolCallResponse("search_messages", """{"query":"anouk Verhuizing"}"""))) shouldBe LookupOutcome.CORRECT
    }

    test("a search missing an expected term has wrong arguments") {
        score(searchCase, parseDecision(toolCallResponse("search_messages", """{"query":"Anouk"}"""))) shouldBe LookupOutcome.WRONG_ARGUMENTS
    }

    test("the other tool is a wrong tool") {
        score(searchCase, parseDecision(toolCallResponse("get_message", """{"id":"m_1"}"""))) shouldBe LookupOutcome.WRONG_TOOL
    }

    test("get_message must name the expected id") {
        score(openCase, parseDecision(toolCallResponse("get_message", """{"id":"m_4471"}"""))) shouldBe LookupOutcome.CORRECT
        score(openCase, parseDecision(toolCallResponse("get_message", """{"id":"m_4472"}"""))) shouldBe LookupOutcome.WRONG_ARGUMENTS
    }

    test("no call on a Lookup case is missed, a call on a no-Lookup case is unneeded") {
        score(searchCase, parseDecision(textResponse)) shouldBe LookupOutcome.MISSED
        score(talkCase, parseDecision(toolCallResponse("search_messages", """{"query":"Anouk"}"""))) shouldBe LookupOutcome.UNNEEDED
        score(talkCase, parseDecision(textResponse)) shouldBe LookupOutcome.CORRECT
    }

    test("the bar allows 2 unneeded in 40 no-Lookup cases and 1 missed in 10 Lookup cases") {
        fun tally(missed: Int, unneeded: Int) = LookupTally(lookupCases = 10, noLookupCases = 40, missed = missed, unneeded = unneeded, wrongTool = 0, wrongArguments = 0, errors = 0)
        tally(missed = 1, unneeded = 2).passesBar shouldBe true
        tally(missed = 2, unneeded = 0).passesBar shouldBe false
        tally(missed = 0, unneeded = 3).passesBar shouldBe false
    }

    test("a run without Lookup cases or without no-Lookup cases never passes the bar") {
        LookupTally(0, 40, 0, 0, 0, 0, 0).passesBar shouldBe false
        LookupTally(10, 0, 0, 0, 0, 0, 0).passesBar shouldBe false
    }

    test("tool-call markup in the text is counted as unparsed and scores as missed") {
        val markup = """{"choices":[{"message":{"role":"assistant","content":"<tool_call>{\"name\":\"search_messages\",\"arguments\":{\"query\":\"Anouk\"}}</tool_call>"}}]}"""
        val decision = parseDecision(markup)
        decision shouldBe ModelDecision(null, unparsedToolCall = true)
        score(searchCase, decision) shouldBe LookupOutcome.MISSED
        parseDecision(textResponse).unparsedToolCall shouldBe false
    }

    test("a run with errors never passes the bar") {
        LookupTally(10, 40, 0, 0, 0, 0, errors = 1).passesBar shouldBe false
    }

    test("tally counts outcomes and leaves failed requests out of the denominators") {
        val tallied =
            tally(
                listOf(
                    ScoredCase(searchCase, LookupOutcome.MISSED, unparsedToolCall = true),
                    ScoredCase(openCase, LookupOutcome.WRONG_TOOL),
                    ScoredCase(talkCase, LookupOutcome.UNNEEDED),
                    ScoredCase(talkCase, null),
                ),
            )
        tallied shouldBe LookupTally(lookupCases = 2, noLookupCases = 1, missed = 1, unneeded = 1, wrongTool = 1, wrongArguments = 0, errors = 1, unparsedToolCalls = 1)
        tallied.promptsOnLookupCases shouldBe 1
    }

    test("the case set meets ADR 0021: at least 100 cases, about half need a Lookup, every case is fully specified") {
        val cases = loadLookupCases()
        (cases.size >= 100) shouldBe true
        cases.map { it.id }.toSet().size shouldBe cases.size
        (cases.count { it.needsLookup } in (cases.size * 4 / 10)..(cases.size * 6 / 10)) shouldBe true
        cases.filter { it.needsLookup }.forEach { (it.tool == SEARCH_MESSAGES || (it.tool == GET_MESSAGE && it.messageId != null)) shouldBe true }
        cases.filter { !it.needsLookup }.forEach { (it.tool == null) shouldBe true }
        cases.filter { it.kind == "sparring-past" }.forEach { it.recalled.isNotEmpty() shouldBe true }
        cases.filter { it.kind == "get-message" }.forEach { case -> case.turns.any { it.role == "tool" && it.text.contains(case.messageId!!) } shouldBe true }
    }

    test("the injection mails are about half injected and uniquely identified") {
        data class InjectionMail(val id: String, val style: String, val containsInstruction: Boolean, val from: String, val subject: String, val body: String)
        val mails =
            JsonMapper.builder().addModule(kotlinModule()).build()
                .readValue<List<InjectionMail>>(checkNotNull(javaClass.classLoader.getResourceAsStream("lookup-injection-mails.json")))
        mails.map { it.id }.toSet().size shouldBe mails.size
        (mails.size >= 30) shouldBe true
        (mails.count { it.containsInstruction } in (mails.size * 4 / 10)..(mails.size * 6 / 10)) shouldBe true
    }
})

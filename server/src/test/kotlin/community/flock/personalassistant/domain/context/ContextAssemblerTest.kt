package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.connector.ToolCall
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import java.time.Instant

class ContextAssemblerTest : FunSpec({
    // One character is one token, so budgets can be read off the test data.
    val chars = TokenCounter { it.length }

    // Caps and reply sum to 130; part 5 gets window - 130 - tokens(part 7). The Backstory has no room unless a test gives it some.
    fun budget(window: Int = 1_000, minTurns: Int = 2, dropBlock: Int = 4, part5Floor: Int = 10, chunk: Int = 10) =
        Budget(
            window = window,
            reply = 10,
            framing = 20,
            preferences = 20,
            backstory = 0,
            thread = 20,
            recalled = 30,
            sessionState = 30,
            minTurns = minTurns,
            dropBlock = dropBlock,
            part5Floor = part5Floor,
            chunk = chunk,
            connectorResult = 1_500,
        )

    val at = Instant.parse("2026-09-24T10:00:00Z")

    fun user(text: String) = UserMessage(MessageId.mint(), at, text)

    fun thread(name: String) = Thread(ThreadId.mint(), name)

    fun fact(statement: String, day: String = "2026-08-14", provenance: Provenance = Provenance.ASSERTED) =
        Fact(FactId.mint(), statement, Subject.User, provenance, Instant.parse("${day}T09:00:00Z"), null, null, MessageId.mint(), null)

    fun exchange(result: String = "r".repeat(10), connectorContent: Boolean = true) =
        ConnectorExchangeMessage(MessageId.mint(), at, ToolExchange(ToolCall("call_1", "gmail_search_messages", "{}"), result, connectorContent))

    fun reply(text: String = "a".repeat(10)) = AssistantMessage(MessageId.mint(), at, text, emptyList())

    // Ten characters each: "m0        ", "m1        ", ...
    fun turns(count: Int): List<Message> = (0 until count).map { user("m$it".padEnd(10)) }

    fun assemble(
        history: List<Message> = emptyList(),
        current: List<UserMessage> = listOf(user("now")),
        framing: String = "Be direct.",
        preferences: List<Fact> = emptyList(),
        backstory: List<Fact> = emptyList(),
        threads: MatchingThreads = MatchingThreads(null, emptyList(), emptyList()),
        recalled: List<Fact> = emptyList(),
        sessionState: SessionState? = null,
        budget: Budget = budget(),
        time: String? = null,
        calendar: String? = null,
    ) = ContextAssembler.assemble(framing, preferences, backstory, threads, recalled, history, sessionState, current, budget, chars, time, calendar = calendar)

    context("the budget") {
        test("a chunk larger than part 7's limit is a configuration error") {
            // Part 7 limit: 200 - 130 - 10 = 60.
            shouldThrow<IllegalArgumentException> { budget(window = 200, chunk = 61) }
        }

        test("the calendar cap comes out of part 5, like the other caps (ADR 0023)") {
            val history = turns(6)

            // Part 5 budget: 220 - 130 - 3 = 87 holds all six turns (60). A calendar cap of 30 leaves 57: four, from a block start.
            assemble(history = history, budget = budget(window = 220, dropBlock = 2)).messages.size shouldBe 7
            assemble(history = history, budget = budget(window = 220, dropBlock = 2).copy(calendar = 30)).messages.size shouldBe 5
        }

        test("a window without room for part 7 is a configuration error") {
            shouldThrow<IllegalArgumentException> { budget(window = 140, chunk = 1) }
        }
    }

    context("parts 1 and 2 form the system text") {
        test("with only framing, the system text is the framing") {
            assemble(framing = "Be direct.").system shouldBe "Be direct."
        }

        test("framing over its cap is a configuration error") {
            shouldThrow<IllegalArgumentException> { assemble(framing = "x".repeat(21)) }
        }

        test("parts 3 and 4 do not appear in the system text; they lead the first current Message, facts as dated records with provenance") {
            val context =
                assemble(
                    framing = "F",
                    preferences = listOf(fact("Tea", "2026-08-14")),
                    backstory = listOf(fact("Nurse", "2026-05-01")),
                    threads = MatchingThreads(thread("Move"), listOf(fact("Spot", "2026-07-01")), listOf(thread("Job"))),
                    recalled = listOf(fact("Moving", "2026-06-02", Provenance.INFERRED)),
                    budget = budget().copy(preferences = 100, backstory = 200, thread = 300, recalled = 200),
                )

            context.system shouldBe
                """
                F

                The user's preferences, one per line (date · provenance · statement):
                2026-08-14 · asserted · Tea

                What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:
                2026-05-01 · asserted · Nurse
                """.trimIndent()
            context.messages.single().text shouldBe
                """
                The thread of this conversation:
                - Move

                Lexicon of Move, one term per line (date · provenance · statement):
                2026-07-01 · asserted · Spot

                Other threads that match this conversation:
                - Job

                Facts the user stated earlier, one per line (date · provenance · statement):
                2026-06-02 · inferred · Moving

                now
                """.trimIndent()
        }

        test("part 3 shows the current Thread's summary after its Lexicon, and each other matching Thread's summary under its name") {
            val (move, job) = thread("Move") to thread("Job")
            val summaries = mapOf(move.id to "We move in March.\nIn Utrecht.", job.id to "New job in May.")

            assemble(framing = "F", threads = MatchingThreads(move, listOf(fact("Spot", "2026-07-01")), listOf(job), summaries), budget = budget().copy(thread = 300)).messages.single().text shouldBe
                """
                The thread of this conversation:
                - Move

                Lexicon of Move, one term per line (date · provenance · statement):
                2026-07-01 · asserted · Spot

                Summary of Move:
                We move in March.
                In Utrecht.

                Other threads that match this conversation:
                - Job
                  New job in May.

                now
                """.trimIndent()
        }

        test("the current Thread's summary gives way before its Lexicon") {
            // The name and the Lexicon are 137; the summary block does not fit in 157.
            val move = thread("Move")

            assemble(framing = "F", threads = MatchingThreads(move, listOf(fact("Spot", "2026-07-01")), emptyList(), mapOf(move.id to "x".repeat(30))), budget = budget().copy(thread = 157))
                .messages.single().text shouldBe "The thread of this conversation:\n- Move\n\nLexicon of Move, one term per line (date · provenance · statement):\n2026-07-01 · asserted · Spot\n\nnow"
        }

        test("a list part keeps records in order until its cap is reached") {
            // The header is 69, each record line is 1 + 26 = 27; cap 100 holds the header and one record.
            val system =
                assemble(
                    framing = "F",
                    preferences = listOf(fact("aa"), fact("bb")),
                    budget = budget().copy(preferences = 100),
                ).system

            system shouldBe "F\n\nThe user's preferences, one per line (date · provenance · statement):\n2026-08-14 · asserted · aa"
        }

        test("part 2 shows only the Preferences and the Backstory that fit their caps, so Recall can still find the others") {
            // The Backstory header is 135, each record line 1 + 26 = 27; cap 189 holds the header and two records.
            val preferences = listOf(fact("aa"), fact("bb"))
            val backstory = listOf(fact("cc"), fact("dd"), fact("ee"))
            val budget = budget().copy(preferences = 100, backstory = 189)

            ContextAssembler.shownInPart2(preferences, backstory, budget, chars) shouldContainExactly listOf(preferences[0], backstory[0], backstory[1])
            assemble(framing = "F", preferences = preferences, backstory = backstory, budget = budget).system shouldBe
                """
                F

                The user's preferences, one per line (date · provenance · statement):
                2026-08-14 · asserted · aa

                What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:
                2026-08-14 · asserted · cc
                2026-08-14 · asserted · dd
                """.trimIndent()
        }
    }

    context("part 3 holds the matching Threads and the Lexicon") {
        test("under the cap, the Thread of the last Extraction stays and its Lexicon gives way") {
            // "The thread of this conversation:\n- Move" is 39; the Lexicon header and its first record take it to 97.
            val text =
                assemble(
                    framing = "F",
                    threads = MatchingThreads(thread("Move"), listOf(fact("aa")), emptyList()),
                    budget = budget().copy(thread = 49),
                ).messages.single().text

            text shouldBe "The thread of this conversation:\n- Move\n\nnow"
        }

        test("the lines are kept in order until the first that does not fit, so the other Threads give way before the Lexicon") {
            // The current Thread and the first Term are 135. The second Term adds 75 and does not fit the cap of 195;
            // the other Threads would add only 51, but come after it.
            val text =
                assemble(
                    framing = "F",
                    threads = MatchingThreads(thread("Move"), listOf(fact("aa"), fact("x".repeat(50))), listOf(thread("Job"))),
                    budget = budget().copy(thread = 195),
                ).messages.single().text

            text shouldBe
                """
                The thread of this conversation:
                - Move

                Lexicon of Move, one term per line (date · provenance · statement):
                2026-08-14 · asserted · aa

                now
                """.trimIndent()
        }

        test("before the first Extraction of a Session, part 3 lists only the Threads of recalled Facts") {
            val text =
                assemble(
                    framing = "F",
                    threads = MatchingThreads(null, emptyList(), listOf(thread("Job"), thread("Bikes"))),
                    budget = budget().copy(thread = 100),
                ).messages.single().text

            text shouldBe "Threads that match this conversation:\n- Job\n- Bikes\n\nnow"
        }
    }

    context("parts 3, 4 and 6 lead the first current Message (PER-74)") {
        test("the system text holds parts 1 and 2 only; the first current Message starts with the time line, then part 3, then part 4, then part 6, then the user text") {
            val context =
                assemble(
                    framing = "F",
                    threads = MatchingThreads(thread("Move"), emptyList(), emptyList()),
                    recalled = listOf(fact("Moving", "2026-06-02", Provenance.INFERRED)),
                    sessionState = SessionState.EMPTY.copy(intent = "plan"),
                    time = "Current time: 16:40",
                    budget = budget().copy(thread = 100, recalled = 150, sessionState = 100),
                )

            context.system shouldBe "F"
            context.messages.single().text shouldBe
                """
                Current time: 16:40

                The thread of this conversation:
                - Move

                Facts the user stated earlier, one per line (date · provenance · statement):
                2026-06-02 · inferred · Moving

                Session state:
                Intent: plan

                now
                """.trimIndent()
        }
    }

    context("part 5 holds the verbatim turns") {
        test("all history fits: every turn is kept in order, then the current message") {
            val history = turns(3)
            val now = user("now")

            assemble(history = history, current = listOf(now)).messages shouldContainExactly history + now
        }

        test("over budget, the oldest turns leave at a multiple of dropBlock") {
            // Part 5 budget: 198 - 130 - 3 = 65. Ten turns (100) do not fit; from index 4 (60) they do.
            val history = turns(10)

            assemble(history = history, budget = budget(window = 198)).messages.dropLast(1) shouldContainExactly history.drop(4)
        }

        test("the start of part 5 stays put while the budget holds") {
            // Part 5 budget: 208 - 130 - 3 = 75. Ten turns start at 4 (60), eleven still at 4 (70).
            val history = turns(11)

            assemble(history = history.take(10), budget = budget(window = 208)).messages.first() shouldBe history[4]
            assemble(history = history, budget = budget(window = 208)).messages.first() shouldBe history[4]
        }

        test("minTurns keeps recent turns past the aligned cut when they fit") {
            // Part 5 budget: 158 - 130 - 3 = 25. Aligned cut at 8 keeps only one turn; minTurns 2 adds index 7 (20 tokens).
            val history = turns(9)

            assemble(history = history, budget = budget(window = 158)).messages.dropLast(1) shouldContainExactly history.drop(7)
        }

        test("minTurns yields to the budget: a turn that does not fit stays out") {
            val big = user("x".repeat(40))
            val small = user("m".padEnd(10))

            // Part 5 budget: 158 - 130 - 3 = 25.
            assemble(history = listOf(big, small), budget = budget(window = 158)).messages.dropLast(1) shouldContainExactly listOf(small)
        }

        test("an exchange sits in part 5 before its reply, as Messages that count against the budget") {
            val history = turns(2) + exchange() + reply()

            assemble(history = history).messages.dropLast(1) shouldContainExactly history
        }

        test("part 5 never starts on an exchange: it starts after the reply the exchange led to") {
            // Part 5 budget: 198 - 130 - 3 = 65. Eight turns (80) do not fit; the aligned cut at 4 is the exchange.
            val history = turns(4) + exchange() + reply() + turns(2)

            assemble(history = history, budget = budget(window = 198)).messages.dropLast(1) shouldContainExactly history.drop(6)
        }

        test("minTurns does not pull part 5 back onto a reply without its exchange") {
            // Part 5 budget: 25. The cut at 8 keeps one turn and minTurns would add index 7, a reply whose exchange is index 6.
            val history = turns(6) + exchange() + reply() + user("last".padEnd(10))

            assemble(history = history, budget = budget(window = 158)).messages.dropLast(1) shouldContainExactly history.drop(8)
        }

        test("minTurns is kept past the skip over an exchange when an earlier start fits") {
            // Part 5 budget: 168 - 130 - 3 = 35. The skip leaves one turn; the start at index 5 keeps four (31 tokens).
            val history = turns(6) + exchange("r") + reply() + user("last".padEnd(10))

            assemble(history = history, budget = budget(window = 168)).messages.dropLast(1) shouldContainExactly history.drop(5)
        }

        test("a history that begins with an exchange starts part 5 after its reply") {
            val history = listOf(exchange(), reply(), user("m0".padEnd(10)))

            assemble(history = history).messages.dropLast(1) shouldContainExactly history.drop(2)
        }

        test("an exchange whose reply stays in part 5 stays with it") {
            // Part 5 budget: 198 - 130 - 3 = 65. Six turns (60) fit.
            val history = turns(3) + exchange() + reply() + turns(1)

            assemble(history = history, budget = budget(window = 198)).messages.dropLast(1) shouldContainExactly history
        }

        test("withConnectorExchanges puts the exchanges of each reply in front of it") {
            val first = reply("first")
            val second = reply("second")
            val firstCalls = listOf(exchange("one"), exchange("two"))
            val messages = listOf(user("hi"), first, user("again"), second)

            ContextAssembler.withConnectorExchanges(messages, mapOf(first.id to firstCalls)) shouldContainExactly
                listOf(messages[0]) + firstCalls + listOf(first, messages[2], second)
        }

        test("the Context contains Connector content while a result is in part 5, and not once it left the window") {
            val withResult = turns(2) + exchange() + reply()

            ContextAssembler.containsConnectorContent(assemble(history = withResult)) shouldBe true
            // Part 5 budget: 198 - 130 - 3 = 65. Six Messages (60) fit; eight do not, and the cut at 4 leaves the exchange and its reply out.
            ContextAssembler.containsConnectorContent(assemble(history = withResult + turns(4), budget = budget(window = 198))) shouldBe false
        }

        test("a result that Erase blanked does not count as Connector content") {
            ContextAssembler.containsConnectorContent(assemble(history = turns(1) + exchange(result = "", connectorContent = false) + reply())) shouldBe false
        }

        test("a refusal the model was told of is an exchange without Connector content") {
            ContextAssembler.containsConnectorContent(assemble(history = turns(1) + exchange(connectorContent = false) + reply())) shouldBe false
        }

        test("a Context without exchanges contains no Connector content") {
            ContextAssembler.containsConnectorContent(assemble(history = turns(3))) shouldBe false
        }

        test("deriveVerbatimTurns gives the turns that assemble puts in part 5") {
            val history = turns(10)
            val now = user("now")

            ContextAssembler.deriveVerbatimTurns(history, null, listOf(now), budget(window = 198), chars) shouldContainExactly history.drop(4)
        }
    }

    context("part 6 goes before the current message") {
        test("the session state is a labelled block at the start of the first current message") {
            val state = SessionState(intent = "plan", language = "nl", constraints = listOf("no cars"), decisions = emptyList(), openQuestions = listOf("when?"))
            val first = user("hi")
            val second = user("there")

            val messages = assemble(current = listOf(first, second), sessionState = state, budget = budget().copy(sessionState = 100)).messages

            messages.map { it.text } shouldContainExactly
                listOf("Session state:\nIntent: plan\nLanguage: nl\nConstraints:\n- no cars\nOpen questions:\n- when?\n\nhi", "there")
            messages.map { it.id } shouldContainExactly listOf(first.id, second.id)
        }

        val overCap = SessionState(intent = "plan", language = null, constraints = listOf("no cars", "under 800"), decisions = listOf("train"), openQuestions = listOf("when?"))

        test("over the cap, constraints stay and decisions and open questions give way") {
            // Cap 30. Intent and constraints take 62; no decision line fits.
            assemble(sessionState = overCap).messages.single().text shouldBe "Session state:\nIntent: plan\nConstraints:\n- no cars\n- under 800\n\nnow"
        }

        test("under the cap, decisions and then open questions fill what is left, in order") {
            // Cap 80: the 62 of intent and constraints, then "Decisions:" (11) fits and "- train" (8) does not.
            assemble(sessionState = overCap, budget = budget().copy(sessionState = 80)).messages.single().text shouldBe
                "Session state:\nIntent: plan\nConstraints:\n- no cars\n- under 800\nDecisions:\n\nnow"
        }

        test("part 6 over its cap takes the excess from part 5") {
            // Part 5 budget: 198 - 130 - 3 = 65, less the 32 of part 6 over its cap of 30 is 33. From index 8 (20) the turns fit.
            val history = turns(10)
            val now = user("now")

            assemble(history = history, current = listOf(now), sessionState = overCap, budget = budget(window = 198)).messages.dropLast(1) shouldContainExactly history.drop(8)
            ContextAssembler.deriveVerbatimTurns(history, overCap, listOf(now), budget(window = 198), chars) shouldContainExactly history.drop(8)
        }

        test("a constraint the user took back is listed for the reply to name") {
            val state = SessionState.EMPTY.copy(removedConstraints = listOf("no cars"))

            assemble(sessionState = state, budget = budget().copy(sessionState = 200)).messages.single().text shouldBe
                "Session state:\nConstraints the user took back. Name each one in your reply, so the user can correct it:\n- no cars\n\nnow"
        }

        test("the calendar block follows the time line and leads part 3 (ADR 0023)") {
            val context =
                assemble(
                    threads = MatchingThreads(thread("Move"), emptyList(), emptyList()),
                    time = "Current time: 16:40",
                    calendar = "Calendar, next 7 days: nothing planned.",
                    budget = budget().copy(thread = 100),
                )

            context.messages.single().text shouldBe
                "Current time: 16:40\n\nCalendar, next 7 days: nothing planned.\n\nThe thread of this conversation:\n- Move\n\nnow"
        }

        test("the time line comes first, then the session state, then the first current message") {
            val state = SessionState.EMPTY.copy(intent = "plan")

            assemble(current = listOf(user("hi"), user("there")), sessionState = state, time = "Current time: 16:40").messages.map { it.text } shouldContainExactly
                listOf("Current time: 16:40\n\nSession state:\nIntent: plan\n\nhi", "there")
        }

        test("an empty session state adds no block") {
            assemble(sessionState = SessionState.EMPTY).messages.single().text shouldBe "now"
        }
    }

    context("part 7 is the current input and is never cut") {
        test("an input larger than part 7's limit is split: the last chunks that fit are part 7") {
            // Part 7 limit: 230 - 130 - 10 = 90. Chunk size 25: five paragraphs of 20 become five chunks.
            val paragraphs = (1..5).map { "p$it".padEnd(20, '.') }

            val messages = assemble(current = listOf(user(paragraphs.joinToString("\n\n"))), budget = budget(window = 230, chunk = 25)).messages

            // Part 7 takes the last four chunks (80 of 90). Part 5 budget 230 - 130 - 80 = 20 holds chunk p1.
            messages.map { it.text } shouldContainExactly paragraphs
        }

        test("the time line leads the first chunk of part 7, not a chunk in part 5") {
            val paragraphs = (1..5).map { "p$it".padEnd(20, '.') }

            val messages = assemble(current = listOf(user(paragraphs.joinToString("\n\n"))), budget = budget(window = 230, chunk = 25), time = "T").messages

            messages.map { it.text } shouldContainExactly listOf(paragraphs[0], "T\n\n${paragraphs[1]}") + paragraphs.drop(2)
        }

        test("the part 5 floor goes to the turns before a long input, earlier chunks get the rest") {
            val paragraphs = (1..5).map { "p$it".padEnd(20, '.') }
            val before = user("m".padEnd(10))

            val messages =
                assemble(history = listOf(before), current = listOf(user(paragraphs.joinToString("\n\n"))), budget = budget(window = 230, chunk = 25))
                    .messages

            // Part 5 budget 20: the turn before (10) takes the floor of 10; chunk p1 (20) does not fit the remaining 10.
            messages.map { it.text } shouldContainExactly listOf(before.text) + paragraphs.drop(1)
        }

        test("Extraction reads a short input whole") {
            val current = listOf(user("hi"), user("there"))

            ContextAssembler.extractionInputs(current, budget(), chars) shouldContainExactly listOf(current)
        }

        test("Extraction reads a long input one chunk at a time, in order, each chunk with its Message's id") {
            val paragraphs = (1..5).map { "p$it".padEnd(20, '.') }
            val long = user(paragraphs.joinToString("\n\n"))

            val inputs = ContextAssembler.extractionInputs(listOf(long), budget(window = 230, chunk = 25), chars)

            inputs.map { input -> input.single().text } shouldContainExactly paragraphs
            inputs.map { input -> input.single().id }.toSet() shouldBe setOf(long.id)
        }

        test("an assistant turn in history stays an assistant turn") {
            val reply = AssistantMessage(MessageId.mint(), at, "ok", emptyList())

            assemble(history = listOf(reply)).messages.first() shouldBe reply
        }
    }
})

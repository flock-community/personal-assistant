package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.ApprovalStore
import community.flock.personalassistant.application.port.outbound.Calendar
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelTurn
import community.flock.personalassistant.application.port.outbound.PageSources
import community.flock.personalassistant.application.port.outbound.PendingExtraction
import community.flock.personalassistant.application.port.outbound.ReplyStats
import community.flock.personalassistant.application.port.outbound.ReplyStreams
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.application.port.outbound.StreamedReply
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.application.port.outbound.UnparseableExtraction
import community.flock.personalassistant.domain.calendar.CalendarBlock
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.ApprovalStatus
import community.flock.personalassistant.domain.connector.ConnectorContent
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.context.Budget
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.context.ContextAssembler
import community.flock.personalassistant.domain.context.MatchingThreads
import community.flock.personalassistant.domain.context.OnboardingLength
import community.flock.personalassistant.domain.context.Place
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.context.SystemFraming
import community.flock.personalassistant.domain.context.TokenCounter
import community.flock.personalassistant.domain.extraction.ChunkPosition
import community.flock.personalassistant.domain.extraction.ExtractionPrompts
import community.flock.personalassistant.domain.extraction.nextSessionState
import community.flock.personalassistant.domain.extraction.nextTitle
import community.flock.personalassistant.domain.extraction.occursIn
import community.flock.personalassistant.domain.extraction.plan
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.recall.fuse
import community.flock.personalassistant.domain.recall.recallQueries
import io.micrometer.observation.ObservationRegistry
import jakarta.annotation.PreDestroy
import java.time.Clock
import java.time.Duration
import java.time.Instant
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import org.slf4j.LoggerFactory
import org.springframework.beans.factory.SmartInitializingSingleton
import org.springframework.boot.context.event.ApplicationReadyEvent
import org.springframework.boot.context.properties.bind.Binder
import org.springframework.context.ApplicationEventPublisher
import org.springframework.context.event.EventListener
import org.springframework.core.NestedExceptionUtils
import org.springframework.core.env.Environment
import org.springframework.stereotype.Service
import org.springframework.transaction.support.TransactionTemplate

/**
 * How many Facts Recall hands to Context Assembly, the full-text score a keyword match needs (ADR 0015), the
 * cosine distance a vector match may not exceed (ADR 0017), and how many of the user's last turns before the batch
 * form the window query.
 */
data class RecallSettings(val limit: Int, val minScore: Double, val maxDistance: Double, val windowTurns: Int = 4)

/**
 * The parts of Context Assembly that can be switched off: the Backstory in part 2, part 4 (recalled Facts), part 6
 * (session state) and the Thread summaries Consolidation writes for part 3. All are on in use; the sparring evaluation
 * (PER-29) switches one off to compare.
 */
data class ContextParts(val backstory: Boolean, val recalled: Boolean, val sessionState: Boolean, val threadSummaries: Boolean)

@Service
class ReplyService(
    private val sessions: SessionRepository,
    private val sessionStates: SessionStateStore,
    private val model: ModelGateway,
    private val facts: FactStore,
    private val threads: ThreadStore,
    private val summaries: ThreadSummaryStore,
    private val consolidation: ConsolidationService,
    private val pages: PageSources,
    private val events: ApplicationEventPublisher,
    private val streams: ReplyStreams,
    private val outbound: OutboundPort,
    private val approvals: ApprovalStore,
    private val calendar: Calendar,
    private val tokens: TokenCounter,
    private val clock: Clock,
    private val transactions: TransactionTemplate,
    private val observations: ObservationRegistry,
    environment: Environment,
) : SmartInitializingSingleton {
    private val log = LoggerFactory.getLogger(javaClass)
    // An unconfigured calendar leaves its cap to part 5.
    private val budget = Binder.get(environment).bind("context", Budget::class.java).get().let { if (calendar.enabled) it else it.copy(calendar = 0) }
    private val calendarDays: Int = environment.getProperty("calendar.days", Int::class.javaObjectType, 7)
    private val onboardingLength = Binder.get(environment).bind("onboarding", OnboardingLength::class.java).get()
    private val place = Binder.get(environment).bind("place", Place::class.java).get()
    private val recallSettings = Binder.get(environment).bind("context.recall", RecallSettings::class.java).get()
    private val parts = Binder.get(environment).bind("context.parts", ContextParts::class.java).get()

    private val replies = Executors.newThreadPerTaskExecutor(java.lang.Thread.ofVirtual().name("replies-", 0).factory())

    // The run of the last queued work of each Session. A Session is absent when it has no work queued or running.
    private val lastRun = ConcurrentHashMap<SessionId, CompletableFuture<Unit>>()

    // The Extractions queued at start, before the server takes batches.
    private var pendingRuns: List<CompletableFuture<Unit>> = emptyList()

    /**
     * Queues the Recall, reply and Extraction of the [batch] and returns. The batches of one Session run one at a time,
     * in the order this function received them (ADR 0015, Order). Batches of different Sessions run in parallel.
     */
    fun replyTo(sessionId: SessionId, batch: List<UserMessage>) {
        inOrder(sessionId) { replyNow(sessionId, batch) }
    }

    /**
     * Queues the rest of the turn that ended in the request the user answered (ADR 0020), in the Session's order. Context
     * Assembly runs again from the stored state, which it reads the same way (ADR 0012).
     */
    fun resume(approvalId: ApprovalId) {
        approvals.find(approvalId)?.let { approval -> inOrder(approval.sessionId) { resumeNow(approval.id) } }
    }

    /**
     * Runs the [work] after the work queued earlier for the Session, also when that work failed. A failure is logged,
     * and the next work of the Session still runs.
     */
    private fun inOrder(sessionId: SessionId, work: () -> Unit): CompletableFuture<Unit> {
        val queued =
            lastRun.compute(sessionId) { _, previous ->
                (previous ?: CompletableFuture.completedFuture(Unit)).handleAsync({ _, _ -> work() }, replies)
            }!!
        queued.whenComplete { _, e ->
            lastRun.remove(sessionId, queued)
            // Threat model, logging requirement 1: only the types, the messages can carry model output.
            if (e != null) {
                val failure = e.cause ?: e
                log.warn(
                    "Queued work failed for session {}: {} (root cause {})",
                    sessionId.value,
                    failure.javaClass.name,
                    NestedExceptionUtils.getMostSpecificCause(failure).javaClass.name,
                )
            }
        }
        return queued
    }

    @PreDestroy
    fun stop() {
        replies.shutdown()
    }

    /** Runs the Recall, reply and Extraction of the [batch] on the calling thread. The evaluations call it; the app calls [replyTo]. */
    fun replyNow(sessionId: SessionId, batch: List<UserMessage>) {
        // ADR 0020: a new Message instead of an answer withdraws the requests waiting in the Session. Done here, in the
        // Session's order, so a turn still running when the Message arrived has stored its request by now.
        approvals.withdrawPending(sessionId)
        val withdrawn = approvals.withdrawnNotTold(sessionId)
        val notes = withdrawn.map { ToolExchange(it.call, OutboundPort.WITHDRAWN_NOTE) }
        runTurn(sessionId, batch, MessageId.mint(), notes, null, withdrawn.map { it.id })
    }

    private fun resumeNow(approvalId: ApprovalId) {
        val approval = approvals.find(approvalId)?.takeIf { it.status in ANSWERED && !it.resumed } ?: return
        val session = sessions.find(approval.sessionId) ?: return
        val batch = session.messages.filterIsInstance<UserMessage>().filter { it.id in approval.answers }
        runTurn(approval.sessionId, batch, approval.replyId, approval.exchanges, approval, emptyList())
    }

    /**
     * One turn: the Recall, then the model, which may ask for Connector calls before it replies. A call that needs an
     * Approval ends the turn (ADR 0020): the request is stored and no reply or Extraction follows. The turn the answer
     * continues is [resuming]. The [carried] exchanges come before the model's own, and the [told] withdrawn requests
     * are the ones the notes among them tell the model about.
     */
    private fun runTurn(
        sessionId: SessionId,
        batch: List<UserMessage>,
        replyId: MessageId,
        carried: List<ToolExchange>,
        resuming: PendingApproval?,
        told: List<ApprovalId>,
    ) = observations.step("turn", "session" to sessionId.value, "messages" to batch.size) { turnInStep(sessionId, batch, replyId, carried, resuming, told) }

    private fun turnInStep(
        sessionId: SessionId,
        batch: List<UserMessage>,
        replyId: MessageId,
        carried: List<ToolExchange>,
        resuming: PendingApproval?,
        told: List<ApprovalId>,
    ) {
        val session = sessions.find(sessionId) ?: return
        val history = ContextAssembler.withConnectorExchanges(session.messages, sessions.exchanges(sessionId)).filter { message -> batch.none { it.id == message.id } }
        val state = sessionStates.find(sessionId)?.takeIf { parts.sessionState }
        val readBack = readBack(session, history)
        val verbatimTurns = ContextAssembler.deriveVerbatimTurns(history, state, batch, budget, tokens, readBack)
        val keptTurnIds = verbatimTurns.map { it.id }.toSet()
        val droppedTurns = history.count { it.id !in keptTurnIds }
        val preferences = facts.findCurrentPreferences()
        val backstory = currentBackstory()
        val lexicon = session.threadId?.let(facts::findCurrentTerms).orEmpty()
        val shown = ContextAssembler.shownInPart2(preferences, backstory, budget, tokens) + lexicon
        val recalled =
            if (!parts.recalled) {
                emptyList()
            } else {
                observations.step("recall", "session" to sessionId.value) { step ->
                    recall(verbatimTurns, batch, shown).also { step.count("recalled", it.size) }
                }
            }
        val now = clock.instant()
        val context = assemble(session, history, state, readBack, batch, preferences, backstory, lexicon, recalled, now, calendarBlock(now))
        // Threat model, logging requirement 1: identifiers, counts and timings only. Never text.
        log.debug(
            "contacting model session={} answers={} turns={} recalled={} systemTokens={} droppedTurns={}",
            sessionId.value,
            batch.map { it.id.value },
            context.messages.size,
            recalled.size,
            tokens.count(context.system),
            droppedTurns,
        )
        val started = Instant.now()
        val answers = batch.map { it.id }
        val meter = ReplyMeter(tokens.count(context.system) + context.messages.sumOf { tokens.count(it.text) }, budget.window)
        // Until the reply is stored, a failure voids what was streamed of it.
        var approvalNeeded: PendingApproval? = null
        val finished =
            try {
                // A restart that finds the turn under way continues after the calls it made, and sends none of them again.
                val exchanges =
                    resuming?.progress ?: (carried + listOfNotNull(resuming?.let { connectorStep(sessionId, it.tool) { outbound.resolve(it) } })).also { start ->
                        resuming?.let { approvals.recordProgress(it.id, start) }
                    }
                val progress: (List<ToolExchange>) -> Unit = { calls -> resuming?.let { approvals.recordProgress(it.id, calls) } }
                when (val end = converse(sessionId, answers, replyId, context, ContextAssembler.containsConnectorContent(context), exchanges, progress) { piece -> streams.delta(sessionId, answers, piece, meter.onPiece()) }) {
                    is Conversation.NeedsApproval -> {
                        transactions.executeWithoutResult {
                            approvals.save(end.approval)
                            resuming?.let { approvals.markResumed(it.id) }
                            approvals.markTold(told)
                        }
                        approvalNeeded = end.approval
                        null
                    }
                    is Conversation.Replied -> {
                        val reply = AssistantMessage(replyId, Instant.now(), end.streamed.text, answers, recalled.map { it.id })
                        observations.step("reply.store", "session" to sessionId.value, "reply" to reply.id.value) {
                            transactions.executeWithoutResult {
                                sessions.appendReply(sessionId, reply, end.exchanges.map { it.copy(result = ConnectorContent.capped(it.result, budget.connectorResult, tokens)) })
                                resuming?.let { approvals.markResumed(it.id) }
                                approvals.markTold(told)
                            }
                        }
                        reply to meter.done(end.streamed.promptTokens, end.streamed.completionTokens)
                    }
                }
            } catch (e: RuntimeException) {
                streams.failed(sessionId, answers)
                throw e
            }
        approvalNeeded?.let { approval ->
            streams.approvalNeeded(sessionId, answers, approval)
            log.debug("approval needed session={} approval={} connector={} tool={}", sessionId.value, approval.id.value, approval.connector, approval.tool)
            return
        }
        val (reply, stats) = checkNotNull(finished)
        streams.done(sessionId, reply, stats)
        log.debug(
            "model replied session={} replyId={} replyTokens={} promptTokens={} tokensPerSecond={} firstTokenMs={} tookMs={}",
            sessionId.value,
            reply.id.value,
            stats.completionTokens,
            stats.promptTokens,
            "%.1f".format(stats.tokensPerSecond),
            meter.firstTokenAfter(started),
            Duration.between(started, reply.authoredAt).toMillis(),
        )
        extract(session, reply, context, verbatimTurns, shown, recalled, batch)
    }

    private sealed interface Conversation {
        data class Replied(val streamed: StreamedReply, val exchanges: List<ToolExchange>) : Conversation

        data class NeedsApproval(val approval: PendingApproval) : Conversation
    }

    /**
     * Asks the model until it replies or asks for a call that needs an Approval. A call a standing Approval covers is
     * sent at once, and what comes of it goes back to the model. After [MAX_CALLS_PER_TURN] calls the model is offered no tools.
     */
    private fun converse(
        sessionId: SessionId,
        answers: List<MessageId>,
        replyId: MessageId,
        context: Context,
        contextTainted: Boolean,
        carried: List<ToolExchange>,
        onProgress: (List<ToolExchange>) -> Unit,
        onDelta: (String) -> Unit,
    ): Conversation {
        val tools = outbound.tools()
        var exchanges = carried
        while (true) {
            val offered = if (exchanges.size < MAX_CALLS_PER_TURN) tools else emptyList()
            val turn =
                observations.step("model.reply", "session" to sessionId.value, "turns" to context.messages.size, "calls" to exchanges.size) { step ->
                    model.streamTurn(context, offered, exchanges, onDelta).also { if (it is ModelTurn.Reply) step.count("replyTokens", it.reply.completionTokens ?: 0) }
                }
            when (turn) {
                is ModelTurn.Reply -> return Conversation.Replied(turn.reply, exchanges)
                is ModelTurn.ToolRequest -> {
                    val inTurn = TurnInProgress(sessionId, answers, replyId, exchanges, contextTainted)
                    val exchange =
                        when (val assessment = outbound.assess(inTurn, turn.call)) {
                            is Assessment.NeedsApproval -> return Conversation.NeedsApproval(assessment.approval)
                            is Assessment.Covered -> connectorStep(sessionId, assessment.call.name) { outbound.send(inTurn, assessment) }
                            Assessment.Refused -> ToolExchange(turn.call, "That is not a tool on offer, or its arguments are not a JSON object. Nothing was sent.")
                        }
                    exchanges += exchange.copy(result = exchange.result + otherCallsNote(turn.ignoredCalls))
                    onProgress(exchanges)
                }
            }
        }
    }

    /** A call through the OutboundPort. Only the name of a tool on offer, never its arguments or what came back. */
    private fun connectorStep(sessionId: SessionId, tool: String, send: () -> ToolExchange): ToolExchange =
        observations.step("connector.call", "session" to sessionId.value, "tool" to tool) { send() }

    /**
     * ADR 0015, Restart: queues the Extraction of each reply that has none, in the order of the replies. This runs
     * before the server takes batches, so a batch of the Session runs after them (ADR 0015, Order).
     */
    override fun afterSingletonsInstantiated() {
        val pending = sessions.pendingExtractions()
        log.debug("pending extractions replyIds={}", pending.map { it.replyId.value })
        pendingRuns = pending.map { extraction -> inOrder(extraction.sessionId) { runPendingExtraction(extraction) } }
        // ADR 0020, Waiting: a request the user answered before the restart continues its turn. A request nobody answered stays pending.
        pendingRuns += approvals.answeredNotResumed().map { approval -> inOrder(approval.sessionId) { resumeNow(approval.id) } }
    }

    /** Returns when the Extractions queued at start are done. */
    @EventListener(ApplicationReadyEvent::class)
    fun awaitPendingExtractions() {
        pendingRuns.forEach { run -> run.handle { _, _ -> }.join() }
    }

    /**
     * Runs the Extraction of the reply on the conversation the reply had. Context Assembly is pure (ADR 0012), so the
     * stored Messages and the Facts the reply recalled give the same prompt, apart from Facts erased or changed since.
     * Parts 2 and 3 hold the Preferences and Lexicon current now, and part 6 the session state stored now and the Read-back
     * Statements current now. The calendar block is left out: it was not stored, and Extraction writes nothing from it
     * (ADR 0023). A long input continues after the chunks whose Extraction ran.
     */
    private fun runPendingExtraction(pending: PendingExtraction) {
        val (sessionId, replyId, chunksDone) = pending
        val session = checkNotNull(sessions.find(sessionId)) { "no session ${sessionId.value} for pending reply ${replyId.value}" }
        val index = session.messages.indexOfFirst { it.id == replyId }
        val reply = session.messages[index] as AssistantMessage
        val asOfReply = session.copy(messages = session.messages.take(index))
        val batch = asOfReply.messages.filterIsInstance<UserMessage>().filter { it.id in reply.answers }
        val history = ContextAssembler.withConnectorExchanges(asOfReply.messages, sessions.exchanges(sessionId)).filter { message -> batch.none { it.id == message.id } }
        val state = sessionStates.find(sessionId)?.takeIf { parts.sessionState }
        val readBack = readBack(asOfReply, history)
        val verbatimTurns = ContextAssembler.deriveVerbatimTurns(history, state, batch, budget, tokens, readBack)
        val preferences = facts.findCurrentPreferences()
        val backstory = currentBackstory()
        val lexicon = asOfReply.threadId?.let(facts::findCurrentTerms).orEmpty()
        val shown = ContextAssembler.shownInPart2(preferences, backstory, budget, tokens) + lexicon
        val recalled = reply.recalled.mapNotNull(facts::findById)
        val context = assemble(asOfReply, history, state, readBack, batch, preferences, backstory, lexicon, recalled, reply.authoredAt)
        extract(asOfReply, reply, context, verbatimTurns, shown, recalled, batch, chunksDone)
    }

    private fun assemble(
        session: Session,
        history: List<Message>,
        state: SessionState?,
        readBack: List<String>,
        batch: List<UserMessage>,
        preferences: List<Fact>,
        backstory: List<Fact>,
        lexicon: List<Fact>,
        recalled: List<Fact>,
        now: Instant,
        calendar: String? = null,
    ): Context =
        observations.step("context.assemble", "session" to session.id.value) { step ->
            assembleInStep(session, history, state, readBack, batch, preferences, backstory, lexicon, recalled, now, calendar).also { step.count("turns", it.messages.size) }
        }

    private fun assembleInStep(
        session: Session,
        history: List<Message>,
        state: SessionState?,
        readBack: List<String>,
        batch: List<UserMessage>,
        preferences: List<Fact>,
        backstory: List<Fact>,
        lexicon: List<Fact>,
        recalled: List<Fact>,
        now: Instant,
        calendar: String?,
    ): Context {
        val threads = matchingThreads(session.threadId, lexicon, recalled)
        val capCuts = ContextAssembler.capCuts(preferences, backstory, threads, recalled, state, readBack, budget, tokens)
        if (capCuts.values.any { it > 0 }) {
            // Threat model, logging requirement 1: a count and a part name only, never the Fact or line a cap drops.
            log.debug(
                "context cap cut session={} preferences={} backstory={} thread={} recalled={} sessionState={}",
                session.id.value,
                capCuts.getValue("preferences"),
                capCuts.getValue("backstory"),
                capCuts.getValue("thread"),
                capCuts.getValue("recalled"),
                capCuts.getValue("sessionState"),
            )
        }
        return ContextAssembler.assemble(
            framing = SystemFraming.forSession(session, place, onboardingLength),
            preferences = preferences,
            backstory = backstory,
            threads = threads,
            recalled = recalled,
            history = history,
            sessionState = state,
            current = batch,
            budget = budget,
            tokens = tokens,
            time = SystemFraming.timeLine(now, place),
            readBack = readBack,
            calendar = calendar,
        )
    }

    /** The calendar block after the time line (ADR 0023), or null when no calendar is configured. */
    private fun calendarBlock(now: Instant): String? =
        if (!calendar.enabled) {
            null
        } else {
            val events = observations.step("calendar.read") { step -> calendar.upcoming(now, calendarDays).also { step.count("events", it?.size ?: 0) } }
            CalendarBlock.render(events, calendarDays, place.zoneId, budget.calendar, tokens)
        }

    /**
     * The Extraction turns after the reply (ADR 0015): one for the batch, or one for each chunk of a long input, in
     * order, starting after the [chunksDone] chunks a run before a restart completed. A run that fails leaves the rest pending.
     */
    private fun extract(
        session: Session,
        reply: AssistantMessage,
        context: Context,
        verbatimTurns: List<Message>,
        shown: List<Fact>,
        recalled: List<Fact>,
        batch: List<UserMessage>,
        chunksDone: Int = 0,
    ) {
        val inputs = ContextAssembler.extractionInputs(batch, budget, tokens)
        // ADR 0021: Extraction writes no Facts from what a Connector returned, so it does not read it.
        val conversation = context.copy(messages = context.messages.filter { it !is ConnectorExchangeMessage })
        for (index in chunksDone until inputs.size) {
            val chunk = if (inputs.size > 1) ChunkPosition(index + 1, inputs.size) else null
            if (!extractOnce(session, reply, conversation, verbatimTurns, shown, recalled, inputs[index], chunk, last = index == inputs.lastIndex)) return
        }
    }

    /**
     * One Extraction turn: writes the Facts the [input] states, supersedes and corrects the known Facts the prompt
     * listed, and updates the Thread and session state of the Session. The writes and the end of the pending
     * Extraction, or of its chunk, are one transaction, so a restart never runs an Extraction whose Facts are stored.
     * Output that does not parse ends the Extraction, or its chunk, and writes nothing; any other failure leaves it
     * pending and returns false.
     */
    private fun extractOnce(
        session: Session,
        reply: AssistantMessage,
        context: Context,
        verbatimTurns: List<Message>,
        shown: List<Fact>,
        recalled: List<Fact>,
        input: List<UserMessage>,
        chunk: ChunkPosition?,
        last: Boolean,
    ): Boolean {
        fun done() = if (last) sessions.extractionDone(reply.id) else sessions.chunkExtracted(reply.id)

        // Earlier chunks of this Extraction changed the Thread, the state and the Facts of the input's Messages.
        val threadId = checkNotNull(sessions.find(session.id)).threadId
        val state = sessionStates.find(session.id) ?: SessionState.EMPTY
        val knownFacts = (recalled + shown + currentFactsOf(verbatimTurns + input)).distinctBy { it.id }
        val prompt = ExtractionPrompts.build(context, reply.text, input, threads.all(), threadId?.let(threads::find), knownFacts, state, chunk)
        log.debug(
            "extraction turn session={} replyId={} chunk={}/{} turns={} knownFacts={} recalled={} fromPart5={} instructionTokens={}",
            session.id.value,
            reply.id.value,
            chunk?.number ?: 1,
            chunk?.of ?: 1,
            context.messages.size + 2,
            knownFacts.size,
            recalled.size,
            knownFacts.size - recalled.size,
            tokens.count(prompt.instruction),
        )
        val started = Instant.now()
        val answer =
            try {
                observations.step("model.extract", "session" to session.id.value, "reply" to reply.id.value, "chunk" to (chunk?.number ?: 1)) { step ->
                    model.extract(prompt).also { step.count("statements", it.statements.size) }
                }
            } catch (e: UnparseableExtraction) {
                // Only the type: the message can carry model output, and logs hold no Personal Data.
                log.warn(
                    "Extraction output did not parse for session {} reply {} batch {} chunk {}: {}; marked done, nothing written",
                    session.id.value,
                    reply.id.value,
                    input.map { it.id.value },
                    chunk?.number ?: 1,
                    e.cause?.javaClass?.name,
                )
                done()
                events.publishEvent(FactsChanged)
                return true
            } catch (e: RuntimeException) {
                log.warn(
                    "Extraction failed for session {} reply {} batch {} chunk {} after {} ms: {}; it runs again at the next start",
                    session.id.value,
                    reply.id.value,
                    input.map { it.id.value },
                    chunk?.number ?: 1,
                    Duration.between(started, Instant.now()).toMillis(),
                    e.javaClass.name,
                )
                return false
            }
        log.debug(
            "extraction answered session={} tookMs={} statements={} supersedes={} corrects={} constraints={} constraintsNotInMessage={} retracted={}",
            session.id.value,
            Duration.between(started, Instant.now()).toMillis(),
            answer.statements.size,
            answer.supersedes.size,
            answer.corrects.size,
            answer.constraints.size,
            answer.constraints.count { !it.occursIn(input) },
            answer.retracted.size,
        )

        val plan = answer.plan(input, prompt.knownFacts)
        val nextState = answer.nextSessionState(state, input, carriedRemovals = if (chunk != null && chunk.number > 1) state.removedConstraints else emptyList())
        // A model call stays outside the transaction. When it fails, the Facts have no embedding (ADR 0017).
        val (saveEmbeddings, correctEmbeddings) =
            embedStatements(session, plan.save.map { (_, statement) -> statement.text } + plan.correct.map { (_, statement) -> statement })
                .let { it.take(plan.save.size) to it.drop(plan.save.size) }
        val (thread, saved) =
            observations.step("facts.write", "session" to session.id.value, "reply" to reply.id.value) { step ->
                checkNotNull(
                    transactions.execute {
                        val thread = threadNamed(answer.thread, threads.all()) ?: threadId?.let(threads::find)
                        // One close time for the batch: the Supersede does not name the Message that caused it. Throwaway.
                        val closedAt = input.maxOf { it.authoredAt }
                        plan.supersede.forEach { facts.supersede(it.id, closedAt) }
                        // A Notebook page can hold the wrong wording until it is written again from its sources alone (ADR 0025).
                        pages.release(plan.correct.map { it.first.id })
                        plan.correct.zip(correctEmbeddings).forEach { (correct, embedding) -> facts.correct(correct.first.id, correct.second, embedding) }
                        // A summary made from a corrected Fact holds the old wording until it is written again (ADR 0014).
                        summaries.markPending(plan.correct.flatMap { (fact, _) -> summaries.threadsMadeFrom(fact.id) }.distinct())
                        val saved =
                            plan.save.zip(saveEmbeddings).map { (save, embedding) ->
                                val (message, statement) = save
                                Fact(
                                    id = FactId.mint(),
                                    statement = statement.text,
                                    subject = Subject.User,
                                    provenance = Provenance.ASSERTED,
                                    validFrom = message.authoredAt,
                                    validTo = null,
                                    // A Preference and Backstory are durable and hold outside any Thread.
                                    threadId = if (statement.preference || statement.backstory) null else thread?.id,
                                    messageId = message.id,
                                    embedding = embedding,
                                    // A Term binds to a Thread; without one it is an ordinary Fact.
                                    part =
                                        when {
                                            statement.preference -> ModelPart.PREFERENCE
                                            statement.backstory -> ModelPart.BACKSTORY
                                            statement.term && thread != null -> ModelPart.TERM
                                            else -> null
                                        },
                                ).also(facts::save)
                            }
                        sessions.update(session.id) { it.copy(threadId = thread?.id, title = answer.nextTitle(it.title)) }
                        sessionStates.save(session.id, nextState)
                        done()
                        thread to saved
                    },
                ).also { (_, saved) ->
                    step.count("saved", saved.size)
                    step.count("superseded", plan.supersede.size)
                    step.count("corrected", plan.correct.size)
                }
            }
        if (plan.correct.isNotEmpty()) consolidation.writePendingSummariesInBackground()
        events.publishEvent(FactsChanged)
        // Thread ids only: a Thread name is model-written text about the user's life.
        log.debug(
            "extracted session={} saved={} superseded={} corrected={} dropped={} thread={}->{} constraints={}->{} removedConstraints={} tookMs={}",
            session.id.value,
            saved.map { it.id.value },
            plan.supersede.map { it.id.value },
            plan.correct.map { it.first.id.value },
            answer.statements.size + answer.supersedes.size + answer.corrects.size - plan.save.size - plan.supersede.size - plan.correct.size,
            threadId?.value,
            thread?.id?.value,
            state.constraints.size,
            nextState.constraints.size,
            nextState.removedConstraints.size,
            Duration.between(started, Instant.now()).toMillis(),
        )
        return true
    }

    /**
     * In Onboarding, part 6 carries the current Statements from the [history] Messages, without Inferences. The reply
     * lists them in the Read-back when the must-haves are covered; the model decides when that is (docs/spec/onboarding.md).
     */
    private fun readBack(session: Session, history: List<Message>): List<String> =
        if (!session.isOnboarding) emptyList() else currentFactsOf(history).filter { it.provenance != Provenance.INFERRED }.map { it.statement }

    private fun currentBackstory(): List<Fact> = if (parts.backstory) facts.findCurrentBackstory() else emptyList()

    /**
     * The current Facts from the user's [messages]: those in part 5, which Recall leaves out, and the input, whose earlier
     * chunks an earlier Extraction run read. Extraction may supersede or correct them.
     */
    private fun currentFactsOf(messages: List<Message>): List<Fact> =
        facts.findByMessages(messages.filterIsInstance<UserMessage>().map { it.id }.distinct()).filter { it.validTo == null }

    /**
     * Part 3: the Thread of the Session's last Extraction with its [lexicon], then the Threads of the [recalled] Facts,
     * best match first, each with its Thread summary.
     */
    private fun matchingThreads(current: ThreadId?, lexicon: List<Fact>, recalled: List<Fact>): MatchingThreads {
        val byId = threads.all().associateBy { it.id }
        val others = recalled.mapNotNull { it.threadId }.distinct().filter { it != current }.mapNotNull(byId::get)
        return MatchingThreads(
            current = current?.let(byId::get),
            lexicon = lexicon,
            others = others,
            summaries =
                if (parts.threadSummaries) {
                    (listOfNotNull(current) + others.map { it.id }).mapNotNull(summaries::find).associate { it.threadId to it.text }
                } else {
                    emptyMap()
                },
        )
    }

    private fun threadNamed(name: String, known: List<Thread>): Thread? {
        val trimmed = name.trim().ifEmpty { return null }
        return known.find { it.name.equals(trimmed, ignoreCase = true) }
            ?: Thread(ThreadId.mint(), trimmed).let { new ->
                threads.save(new)
                threads.all().first { it.name.equals(trimmed, ignoreCase = true) }
            }
    }

    /**
     * Current Facts of any Thread that match the user's words, best match first: the batch and the window (the last
     * [RecallSettings.windowTurns] user turns of part 5, excluding the batch) each searched by keyword and by vector,
     * the four ranked lists merged by rank in that order, batch first (ADR 0015 amendment, ADR 0017). Both queries are
     * capped at [RecallSettings.limit] candidates, which also caps the fused result (ADR 0015, PER-90 amendment: a
     * separate window-limit cap was tried and removed, no value cleared both evaluation bars). Without the embedding
     * model, the two keyword searches alone. The
     * assistant's replies are not searched. Facts from the batch and from part 5 are left out, because the model reads
     * their Messages verbatim (ADR 0015), and parts 2 and 3 already show the [shown] Facts. A Preference or Backstory
     * that part 2 has no room for is not shown, so it can be recalled (ADR 0019).
     */
    private fun recall(verbatimTurns: List<Message>, batch: List<UserMessage>, shown: List<Fact>): List<Fact> {
        val (batchQuery, windowQuery) = recallQueries(verbatimTurns, batch, recallSettings.windowTurns)
        val batchIds = batch.map { it.id }.toSet()
        val searched = verbatimTurns.filterIsInstance<UserMessage>().filter { it.id !in batchIds } + batch
        val readVerbatim = searched.map { it.id }.toSet()
        val shownIds = shown.map { it.id }.toSet()
        val earlier = { fact: Fact -> fact.messageId !in readVerbatim && fact.id !in shownIds }
        fun keyword(query: String, limit: Int) = facts.searchByKeyword(query, limit, recallSettings.minScore).filter(earlier)
        fun vector(query: String, limit: Int) = embedQuery(query)?.let { facts.searchByEmbedding(it, limit, recallSettings.maxDistance) }.orEmpty().filter(earlier)
        return fuse(
            listOf(
                keyword(batchQuery, recallSettings.limit),
                vector(batchQuery, recallSettings.limit),
                keyword(windowQuery, recallSettings.limit),
                vector(windowQuery, recallSettings.limit),
            ),
            recallSettings.limit,
        )
    }

    private fun embedQuery(query: String): FloatArray? {
        if (query.isBlank()) return null
        return try {
            observations.step("model.embed") { step -> model.embedQuery(query).also { step.count("texts", 1) } }
        } catch (e: RuntimeException) {
            log.warn("Embedding the Recall query failed: {}; Recall uses the keyword search only", e.javaClass.name)
            null
        }
    }

    /** The embedding of each Statement, in order, or a null for each when the embedding model does not answer. */
    private fun embedStatements(session: Session, statements: List<String>): List<FloatArray?> =
        try {
            // Nothing to embed crosses no arrow.
            if (statements.isEmpty()) {
                model.embedStatements(statements)
            } else {
                observations.step("model.embed", "session" to session.id.value) { step ->
                    model.embedStatements(statements).also { step.count("texts", statements.size) }
                }
            }
        } catch (e: RuntimeException) {
            log.warn("Embedding {} Statements for session {} failed: {}; they are embedded at the next start", statements.size, session.id.value, e.javaClass.name)
            List(statements.size) { null }
        }
}

private const val MAX_CALLS_PER_TURN = 4

private fun otherCallsNote(ignored: Int) = if (ignored == 0) "" else "\nYou asked for $ignored more call(s) in the same message. Only this one was handled. Ask again for the rest."

private val ANSWERED = setOf(ApprovalStatus.ALLOWED, ApprovalStatus.DENIED)

/**
 * Counts one streamed reply for the meters (docs/spec/streaming.md). Until the model reports its own counts, the prompt
 * is the estimate Context Assembly works with and each streamed piece counts as one token, which is what llama-server
 * and oMLX send.
 */
private class ReplyMeter(private val estimatedPrompt: Int, private val window: Int) {
    private var firstToken: Instant? = null
    private var pieces = 0

    fun onPiece(): ReplyStats {
        val now = Instant.now()
        if (firstToken == null) firstToken = now
        pieces++
        return stats(estimatedPrompt, pieces, now)
    }

    fun done(promptTokens: Int?, completionTokens: Int?): ReplyStats = stats(promptTokens ?: estimatedPrompt, completionTokens ?: pieces, Instant.now())

    fun firstTokenAfter(started: Instant): Long? = firstToken?.let { Duration.between(started, it).toMillis() }

    // One token has no rate yet: the time between tokens is what the rate measures.
    private fun stats(prompt: Int, completion: Int, now: Instant): ReplyStats {
        val seconds = firstToken?.let { Duration.between(it, now).toNanos() / 1e9 } ?: 0.0
        val rate = if (completion > 1 && seconds > 0) (completion - 1) / seconds else 0.0
        return ReplyStats(prompt, completion, window, rate)
    }
}

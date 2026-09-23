type MessageId = String(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/g)
type SessionId = String
type ClientGroupRef = String
type Instant = String

type UserMessage {
  messageId: MessageId,
  authoredAt: Instant,
  text: String
}

type AssistantMessage {
  messageId: MessageId,
  authoredAt: Instant,
  text: String,
  answers: MessageId[]
}

type Message = UserMessage | AssistantMessage

type SendMessages {
  sessionId: SessionId?,
  clientGroupRef: ClientGroupRef?,
  messages: UserMessage[]
}

type SendMessagesReceipt {
  sessionId: SessionId,
  accepted: MessageId[]
}

type Session {
  sessionId: SessionId,
  openedAt: Instant,
  messages: Message[]
}

type Problem {
  code: String,
  description: String?
}

endpoint PostMessages POST SendMessages /messages -> {
  200 -> SendMessagesReceipt
  400 -> Problem
}

endpoint GetSession GET /sessions/{id: SessionId} -> {
  200 -> Session
  404 -> Problem
}

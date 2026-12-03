use std::collections::HashMap;
use std::sync::Mutex;

use pa_application::port::outbound::{ReplyFailure, ReplyStats, ReplyStreams};
use pa_domain::connector::PendingApproval;
use pa_domain::model::{AssistantMessage, MessageId, SessionId};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;

/// About a minute of tokens at the speed the desktop writes. A client that falls further behind is dropped; it
/// reconnects and gets a snapshot.
const MAX_QUEUED: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReplyEventKind {
    /// The reply so far, sent when a client connects mid-reply.
    Snapshot,
    /// The next piece of the reply, to append.
    Delta,
    /// The stored reply, whole.
    Done,
    /// The reply failed before it was stored: what was streamed of it is void.
    Failed,
    /// The model asked for a call that leaves the machine and the turn ended without a reply (ADR 0020).
    ApprovalNeeded,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyStatsDto {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub window: usize,
    pub tokens_per_second: f64,
}

/// The ReplyStream channel's message (`session.ws`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyEvent {
    pub kind: ReplyEventKind,
    pub session_id: String,
    pub answers: Vec<String>,
    pub text: String,
    pub stats: ReplyStatsDto,
    /// The request to show in full, with APPROVAL_NEEDED.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<Value>,
    /// Why the reply failed, with FAILED (ADR 0052).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<FailureReason>,
    /// What did not fit, with FAILED for OUT_OF_MEMORY.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortfall: Option<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FailureReason {
    /// The model server had no memory to load the model.
    OutOfMemory,
    /// The user stopped the reply.
    Cancelled,
    /// Any other failure; the client is told no more.
    Other,
}

impl ReplyEvent {
    fn new(
        kind: ReplyEventKind,
        session_id: &SessionId,
        answers: &[MessageId],
        text: &str,
        stats: ReplyStats,
    ) -> Self {
        Self {
            kind,
            session_id: session_id.0.clone(),
            answers: answers.iter().map(ToString::to_string).collect(),
            text: text.to_string(),
            stats: ReplyStatsDto {
                prompt_tokens: stats.prompt_tokens,
                completion_tokens: stats.completion_tokens,
                window: stats.window,
                tokens_per_second: stats.tokens_per_second,
            },
            approval: None,
            failure: None,
            shortfall: None,
        }
    }
}

struct Stream {
    sender: broadcast::Sender<ReplyEvent>,
    in_flight: Option<ReplyEvent>,
}

/// Where replies go while the model writes them, and where the stream clients of a Session subscribe. A view only:
/// the stored reply is the one the session repository holds (ADR 0011).
#[derive(Default)]
pub struct ReplyStreamHub {
    // One entry per Session streamed since start. A user's Sessions are few, so entries are never removed: removing
    // one would race with a client connecting to it.
    streams: Mutex<HashMap<SessionId, Stream>>,
}

/// A client's view of one Session's stream: the reply so far, if one is being written, then every later event.
pub struct Subscription {
    pub snapshot: Option<ReplyEvent>,
    pub events: broadcast::Receiver<ReplyEvent>,
}

impl ReplyStreamHub {
    pub fn subscribe(&self, session_id: &SessionId) -> Subscription {
        self.with(session_id, |stream| Subscription {
            snapshot: stream.in_flight.clone(),
            events: stream.sender.subscribe(),
        })
    }

    fn with<T>(&self, session_id: &SessionId, f: impl FnOnce(&mut Stream) -> T) -> T {
        let mut streams = self.streams.lock().expect("streams lock");
        let stream = streams
            .entry(session_id.clone())
            .or_insert_with(|| Stream { sender: broadcast::channel(MAX_QUEUED).0, in_flight: None });
        f(stream)
    }
}

impl ReplyStreams for ReplyStreamHub {
    fn delta(&self, session_id: &SessionId, answers: &[MessageId], piece: &str, stats: ReplyStats) {
        self.with(session_id, |stream| {
            let so_far = stream.in_flight.as_ref().map_or(String::new(), |e| e.text.clone()) + piece;
            stream.in_flight =
                Some(ReplyEvent::new(ReplyEventKind::Snapshot, session_id, answers, &so_far, stats));
            let _ =
                stream.sender.send(ReplyEvent::new(ReplyEventKind::Delta, session_id, answers, piece, stats));
        });
    }

    fn done(&self, session_id: &SessionId, reply: &AssistantMessage, stats: ReplyStats) {
        self.with(session_id, |stream| {
            stream.in_flight = None;
            let _ = stream.sender.send(ReplyEvent::new(
                ReplyEventKind::Done,
                session_id,
                &reply.answers,
                &reply.text,
                stats,
            ));
        });
    }

    fn approval_needed(&self, session_id: &SessionId, answers: &[MessageId], approval: &PendingApproval) {
        self.with(session_id, |stream| {
            stream.in_flight = None;
            let event = ReplyEvent {
                approval: Some(super::http::approval_request(approval)),
                ..ReplyEvent::new(
                    ReplyEventKind::ApprovalNeeded,
                    session_id,
                    answers,
                    "",
                    ReplyStats::default(),
                )
            };
            let _ = stream.sender.send(event);
        });
    }

    fn failed(&self, session_id: &SessionId, answers: &[MessageId], failure: &ReplyFailure) {
        self.with(session_id, |stream| {
            stream.in_flight = None;
            let (reason, shortfall) = match failure {
                ReplyFailure::OutOfMemory(shortfall) => {
                    (FailureReason::OutOfMemory, Some(super::http::memory_shortfall(shortfall)))
                }
                ReplyFailure::Cancelled => (FailureReason::Cancelled, None),
                ReplyFailure::Other => (FailureReason::Other, None),
            };
            let _ = stream.sender.send(ReplyEvent {
                failure: Some(reason),
                shortfall,
                ..ReplyEvent::new(ReplyEventKind::Failed, session_id, answers, "", ReplyStats::default())
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use pa_application::port::outbound::MemoryShortfall;

    use super::*;

    fn stats() -> ReplyStats {
        ReplyStats { prompt_tokens: 10, completion_tokens: 1, window: 100, tokens_per_second: 0.0 }
    }

    #[tokio::test]
    async fn a_client_that_connects_mid_reply_gets_the_reply_so_far_then_the_rest() {
        let hub = ReplyStreamHub::default();
        let session = SessionId("s".into());
        let answers = [MessageId::mint()];
        hub.delta(&session, &answers, "Hel", stats());
        hub.delta(&session, &answers, "lo", stats());

        let mut subscription = hub.subscribe(&session);
        hub.delta(&session, &answers, "!", stats());

        let snapshot = subscription.snapshot.expect("a reply is being written");
        assert_eq!((snapshot.kind, snapshot.text.as_str()), (ReplyEventKind::Snapshot, "Hello"));
        let next = subscription.events.recv().await.unwrap();
        assert_eq!((next.kind, next.text.as_str()), (ReplyEventKind::Delta, "!"));
    }

    #[tokio::test]
    async fn a_stored_or_failed_reply_leaves_no_snapshot() {
        let hub = ReplyStreamHub::default();
        let session = SessionId("s".into());
        let answers = [MessageId::mint()];
        hub.delta(&session, &answers, "Hel", stats());
        hub.failed(&session, &answers, &ReplyFailure::Other);

        assert!(hub.subscribe(&session).snapshot.is_none());
    }

    #[tokio::test]
    async fn a_failed_reply_says_why_and_what_did_not_fit() {
        let hub = ReplyStreamHub::default();
        let session = SessionId("s".into());
        let answers = [MessageId(uuid::Uuid::nil())];
        let mut subscription = hub.subscribe(&session);
        let shortfall = MemoryShortfall {
            model: "big".into(),
            model_gb: Some(18.0),
            ceiling_gb: None,
            fits: vec!["small".into()],
            size_unknown: vec![],
            at: "2026-11-06T13:44:25Z".parse().unwrap(),
        };
        hub.failed(&session, &answers, &ReplyFailure::OutOfMemory(shortfall));
        hub.failed(&session, &answers, &ReplyFailure::Cancelled);

        let mut next = async || serde_json::to_value(subscription.events.recv().await.unwrap()).unwrap();
        let stats =
            serde_json::json!({"promptTokens":0,"completionTokens":0,"window":0,"tokensPerSecond":0.0});
        assert_eq!(
            next().await,
            serde_json::json!({"kind":"FAILED","sessionId":"s","answers":["00000000-0000-0000-0000-000000000000"],
                "text":"","stats":stats,"failure":"OUT_OF_MEMORY","shortfall":{"model":"big","modelGb":18.0,
                "ceilingGb":null,"fits":["small"],"sizeUnknown":[],"at":"2026-11-06T13:44:25Z"}})
        );
        assert_eq!(
            next().await,
            serde_json::json!({"kind":"FAILED","sessionId":"s","answers":["00000000-0000-0000-0000-000000000000"],
                "text":"","stats":stats,"failure":"CANCELLED"})
        );
    }

    #[test]
    fn an_event_serialises_as_the_reply_stream_channel_message() {
        let event = ReplyEvent::new(ReplyEventKind::Delta, &SessionId("s".into()), &[], "x", stats());
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            serde_json::json!({"kind":"DELTA","sessionId":"s","answers":[],"text":"x","stats":{"promptTokens":10,"completionTokens":1,"window":100,"tokensPerSecond":0.0}})
        );
    }
}

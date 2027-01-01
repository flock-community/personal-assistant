use std::collections::HashMap;
use std::sync::Mutex;

use pa_application::port::outbound::{ReplyFailure, ReplyStats, ReplyStreams};
use pa_contract::model::failure_reason::FailureReason;
use pa_contract::model::message_id::MessageId as WireMessageId;
pub use pa_contract::model::reply_event::ReplyEvent;
use pa_contract::model::reply_event_kind::ReplyEventKind;
use pa_contract::model::reply_stats::ReplyStats as WireStats;
use pa_contract::model::session_id::SessionId as WireSessionId;
use pa_domain::connector::PendingApproval;
use pa_domain::model::{AssistantMessage, MessageId, SessionId};
use tokio::sync::broadcast;

/// About a minute of tokens at the speed the desktop writes. A client that falls further behind is dropped; it
/// reconnects and gets a snapshot.
const MAX_QUEUED: usize = 2_000;

fn reply_event(
    kind: ReplyEventKind,
    session_id: &SessionId,
    answers: &[MessageId],
    text: &str,
    stats: ReplyStats,
) -> ReplyEvent {
    ReplyEvent {
        kind,
        session_id: WireSessionId { value: session_id.0.clone() },
        answers: answers.iter().map(|id| WireMessageId { value: id.to_string() }).collect(),
        text: text.to_string(),
        stats: WireStats {
            prompt_tokens: stats.prompt_tokens as i64,
            completion_tokens: stats.completion_tokens as i64,
            window: stats.window as i64,
            tokens_per_second: stats.tokens_per_second,
        },
        approval: None,
        failure: None,
        shortfall: None,
    }
}

/// What a client that connects is told about Messages whose reply was lost: FAILED, as when the reply failed while it
/// was connected. Why it was lost is not kept.
pub fn lost_event(session_id: &SessionId, lost: &[MessageId]) -> Option<ReplyEvent> {
    (!lost.is_empty()).then(|| ReplyEvent {
        failure: Some(FailureReason::OTHER),
        ..reply_event(ReplyEventKind::FAILED, session_id, lost, "", ReplyStats::default())
    })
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
                Some(reply_event(ReplyEventKind::SNAPSHOT, session_id, answers, &so_far, stats));
            let _ = stream.sender.send(reply_event(ReplyEventKind::DELTA, session_id, answers, piece, stats));
        });
    }

    fn done(&self, session_id: &SessionId, reply: &AssistantMessage, stats: ReplyStats) {
        self.with(session_id, |stream| {
            stream.in_flight = None;
            let _ = stream.sender.send(reply_event(
                ReplyEventKind::DONE,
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
                ..reply_event(ReplyEventKind::APPROVALNEEDED, session_id, answers, "", ReplyStats::default())
            };
            let _ = stream.sender.send(event);
        });
    }

    fn failed(&self, session_id: &SessionId, answers: &[MessageId], failure: &ReplyFailure) {
        self.with(session_id, |stream| {
            stream.in_flight = None;
            let (reason, shortfall) = match failure {
                ReplyFailure::OutOfMemory(shortfall) => {
                    (FailureReason::OUTOFMEMORY, Some(super::http::memory_shortfall(shortfall)))
                }
                ReplyFailure::Cancelled => (FailureReason::CANCELLED, None),
                ReplyFailure::Other => (FailureReason::OTHER, None),
            };
            let _ = stream.sender.send(ReplyEvent {
                failure: Some(reason),
                shortfall,
                ..reply_event(ReplyEventKind::FAILED, session_id, answers, "", ReplyStats::default())
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use pa_application::port::outbound::MemoryShortfall;

    use pa_contract::Wire;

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
        assert_eq!((snapshot.kind, snapshot.text.as_str()), (ReplyEventKind::SNAPSHOT, "Hello"));
        let next = subscription.events.recv().await.unwrap();
        assert_eq!((next.kind, next.text.as_str()), (ReplyEventKind::DELTA, "!"));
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

        let mut next = async || Wire::value(&subscription.events.recv().await.unwrap());
        let stats =
            serde_json::json!({"promptTokens":0,"completionTokens":0,"window":0,"tokensPerSecond":0.0});
        assert_eq!(
            next().await,
            serde_json::json!({"kind":"FAILED","sessionId":"s","answers":["00000000-0000-0000-0000-000000000000"],
                "text":"","stats":stats,"failure":"OUT_OF_MEMORY","shortfall":{"model":"big","modelGb":18.0,
                "fits":["small"],"sizeUnknown":[],"at":"2026-11-06T13:44:25Z"}})
        );
        assert_eq!(
            next().await,
            serde_json::json!({"kind":"FAILED","sessionId":"s","answers":["00000000-0000-0000-0000-000000000000"],
                "text":"","stats":stats,"failure":"CANCELLED"})
        );
    }

    #[test]
    fn an_event_serialises_as_the_reply_stream_channel_message_without_what_it_leaves_out() {
        let event = reply_event(ReplyEventKind::DELTA, &SessionId("s".into()), &[], "x", stats());
        assert_eq!(
            Wire::value(&event),
            serde_json::json!({"kind":"DELTA","sessionId":"s","answers":[],"text":"x","stats":{"promptTokens":10,"completionTokens":1,"window":100,"tokensPerSecond":0.0}})
        );
    }
}

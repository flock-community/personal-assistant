//! The reply the model is still writing, and the meters shown with it (docs/spec/streaming.md). The same rules as the
//! client's `streaming.ts`.

use crate::api::{ReplyEvent, ReplyEventKind, ReplyStats};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub answers: Vec<String>,
    pub text: String,
    /// The reply is stored; the draft stays until the stored reply is on screen.
    pub done: bool,
}

pub fn apply(draft: Option<Draft>, event: &ReplyEvent) -> Option<Draft> {
    let answers: Vec<String> = event.answers.iter().map(|id| id.value.clone()).collect();
    let fresh = |done| Some(Draft { answers: answers.clone(), text: event.text.clone(), done });
    match event.kind {
        ReplyEventKind::SNAPSHOT => fresh(false),
        ReplyEventKind::DELTA => match draft {
            Some(mut d) if d.answers == answers => {
                d.text.push_str(&event.text);
                Some(d)
            }
            _ => fresh(false),
        },
        ReplyEventKind::DONE => fresh(true),
        ReplyEventKind::FAILED | ReplyEventKind::APPROVALNEEDED => draft.filter(|d| d.answers != answers),
    }
}

/// On (re)connecting, a draft still being written is dropped: a snapshot follows if it still is.
pub fn on_reconnect(draft: Option<Draft>) -> Option<Draft> {
    draft.filter(|d| d.done)
}

pub const CONTEXT_CELLS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meters {
    pub context_percent: u32,
    pub tokens_per_second: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Filling,
    Full,
}

pub fn meters(stats: &ReplyStats) -> Option<Meters> {
    (stats.window > 0).then(|| Meters {
        context_percent: (100.0 * stats.prompt_tokens as f64 / stats.window as f64).round().min(100.0) as u32,
        tokens_per_second: stats.tokens_per_second.round().max(0.0) as u32,
    })
}

pub fn filled_cells(context_percent: u32) -> usize {
    ((context_percent as f64 * CONTEXT_CELLS as f64 / 100.0).round() as usize).min(CONTEXT_CELLS)
}

/// maat's thresholds: calm below half, a warning from half, full from 80%.
pub fn level(context_percent: u32) -> Level {
    match context_percent {
        80.. => Level::Full,
        50.. => Level::Filling,
        _ => Level::Ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{MessageId, SessionId};

    fn event(kind: ReplyEventKind, answers: &[&str], text: &str) -> ReplyEvent {
        ReplyEvent {
            kind,
            session_id: SessionId { value: "s".into() },
            answers: answers.iter().map(|a| MessageId { value: a.to_string() }).collect(),
            text: text.into(),
            stats: ReplyStats::default(),
            ..Default::default()
        }
    }

    #[test]
    fn deltas_append_to_the_draft_of_the_same_reply() {
        let d = apply(None, &event(ReplyEventKind::DELTA, &["m1"], "Why "));
        let d = apply(d, &event(ReplyEventKind::DELTA, &["m1"], "now?"));
        assert_eq!(d.as_ref().unwrap().text, "Why now?");
        let d = apply(d, &event(ReplyEventKind::DELTA, &["m2"], "So"));
        assert_eq!(d.unwrap().text, "So", "a delta of another reply starts a new draft");
    }

    #[test]
    fn a_snapshot_replaces_and_done_holds_the_stored_text() {
        let d = apply(Some(Draft::default()), &event(ReplyEventKind::SNAPSHOT, &["m1"], "Wh"));
        assert_eq!(d.as_ref().unwrap().text, "Wh");
        let d = apply(d, &event(ReplyEventKind::DONE, &["m1"], "Why now?")).unwrap();
        assert!(d.done && d.text == "Why now?");
    }

    #[test]
    fn a_failure_voids_only_its_own_draft() {
        let d = apply(None, &event(ReplyEventKind::DELTA, &["m1"], "x"));
        assert!(apply(d.clone(), &event(ReplyEventKind::FAILED, &["m1"], "")).is_none());
        assert_eq!(apply(d.clone(), &event(ReplyEventKind::FAILED, &["m9"], "")), d);
    }

    #[test]
    fn a_reconnect_drops_a_draft_still_being_written() {
        let writing = Draft { answers: vec!["m".into()], text: "x".into(), done: false };
        assert_eq!(on_reconnect(Some(writing.clone())), None);
        let stored = Draft { done: true, ..writing };
        assert_eq!(on_reconnect(Some(stored.clone())), Some(stored));
    }

    #[test]
    fn meters_need_a_window() {
        let stats =
            ReplyStats { prompt_tokens: 5440, window: 16000, tokens_per_second: 23.4, ..Default::default() };
        assert_eq!(meters(&stats), Some(Meters { context_percent: 34, tokens_per_second: 23 }));
        assert_eq!(meters(&ReplyStats::default()), None);
        let over = ReplyStats { prompt_tokens: 20000, window: 16000, ..Default::default() };
        assert_eq!(meters(&over).unwrap().context_percent, 100);
    }

    #[test]
    fn the_bar_fills_in_eighths_and_warns_from_half() {
        assert_eq!((filled_cells(0), filled_cells(34), filled_cells(100)), (0, 3, 8));
        assert_eq!((level(49), level(50), level(80)), (Level::Ok, Level::Filling, Level::Full));
    }
}

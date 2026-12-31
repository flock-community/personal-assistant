//! Recall ranking: the queries Recall searches with, the fusion of its ranked lists (ADR 0015, ADR 0017), and the
//! prompt with which the chat model chooses among them (ADR 0097).

use std::collections::HashMap;
use std::hash::Hash;

use chrono::NaiveDate;

use crate::context::record;
use crate::model::{Fact, Message, UserMessage};

// The constant of the RRF paper (Cormack et al., 2009). It limits how far the first rank of one list outweighs the rest.
const K: f64 = 60.0;

/// The batch query and the window query: the batch's Messages joined, then the last `window_turns` user turns of
/// `verbatim_turns` (part 5) that are not part of the batch, joined, oldest first. Each is searched by keyword and by
/// vector, giving four ranked lists in the order [batch keyword, batch vector, window keyword, window vector], so
/// RRF's tie rule favours the batch.
pub fn recall_queries(
    verbatim_turns: &[Message],
    batch: &[UserMessage],
    window_turns: usize,
) -> (String, String) {
    let in_batch = |message: &UserMessage| batch.iter().any(|b| b.id == message.id);
    let window: Vec<&UserMessage> =
        verbatim_turns.iter().filter_map(Message::as_user).filter(|message| !in_batch(message)).collect();
    let window = &window[window.len().saturating_sub(window_turns)..];
    (
        batch.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n"),
        window.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n"),
    )
}

/// Merges ranked lists into one by reciprocal rank fusion (ADR 0017): each item scores the sum of 1 / (K + rank)
/// over the lists that hold it. Equal scores keep the order of first appearance, lists taken in the order given.
/// Returns at most `limit` items, best first.
pub fn fuse<T: Clone + Eq + Hash>(rankings: &[Vec<T>], limit: usize) -> Vec<T> {
    let mut order: Vec<T> = Vec::new();
    let mut scores: HashMap<T, f64> = HashMap::new();
    let deepest = rankings.iter().map(Vec::len).max().unwrap_or(0);
    for rank in 0..deepest {
        for item in rankings.iter().filter_map(|ranking| ranking.get(rank)) {
            let score = 1.0 / (K + rank as f64 + 1.0);
            match scores.get_mut(item) {
                Some(total) => *total += score,
                None => {
                    scores.insert(item.clone(), score);
                    order.push(item.clone());
                }
            }
        }
    }
    // A stable sort keeps the order of first appearance among equal scores.
    order.sort_by(|a, b| scores[b].total_cmp(&scores[a]));
    order.truncate(limit);
    order
}

const CHOICE_INSTRUCTION: &str = "\
You choose which stored facts about the user help to answer their newest message.
A fact helps when a good reply would use it: it answers the question, or it is something the assistant must take into account (an allergy, a plan, a limit, a date).
A fact that only shares a word or a topic does not help. For thanks, greetings and small talk, no fact helps. When the message asks for something none of the facts say, no fact helps.
Reply with the numbers of the facts that help, separated by commas, or with none.";

/// One model call that chooses Facts: `instruction` as the system message, `input` as the user message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoicePrompt {
    pub instruction: String,
    pub input: String,
}

/// The characters of each part of the conversation the choice reads: a Message can hold a whole Document, and the user
/// waits for this call.
const CHOICE_CHARS: usize = 2_000;

/// Asks which of `candidates` help with `batch`. `window` is the user's turns before it (see [`recall_queries`]), and
/// `answered` the assistant's last reply, without which "yes, please" says nothing.
pub fn choice_prompt(
    candidates: &[Fact],
    window: &str,
    answered: &str,
    batch: &str,
    today: NaiveDate,
) -> ChoicePrompt {
    let facts: Vec<String> =
        candidates.iter().enumerate().map(|(i, fact)| format!("{}. {}", i + 1, record(fact))).collect();
    let mut input = format!("Today is {today}.\n\nFacts:\n{}\n\n", facts.join("\n"));
    for (label, text) in [
        ("Earlier messages of the user", window),
        ("The assistant's last reply", answered),
        ("Newest message of the user", batch),
    ] {
        if !text.is_empty() {
            input.push_str(&format!("{label}:\n{}\n\n", last_chars(text)));
        }
    }
    ChoicePrompt { instruction: CHOICE_INSTRUCTION.into(), input: input.trim_end().into() }
}

/// The end of a text, where a Message most often holds its question.
fn last_chars(text: &str) -> &str {
    match text.char_indices().rev().nth(CHOICE_CHARS - 1) {
        Some((start, _)) => &text[start..],
        None => text,
    }
}

/// The candidates the reply names, in their own order. None when the reply is anything else than "none" or numbers of
/// candidates separated by commas.
pub fn chosen(reply: &str, candidates: &[Fact]) -> Option<Vec<Fact>> {
    let reply = reply.trim().trim_end_matches('.');
    if reply.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let numbers: Vec<usize> = reply.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    if numbers.iter().any(|n| !(1..=candidates.len()).contains(n)) {
        return None;
    }
    let named = |(i, fact): (usize, &Fact)| numbers.contains(&(i + 1)).then(|| fact.clone());
    Some(candidates.iter().enumerate().filter_map(named).collect())
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::model::{AssistantMessage, FactId, MessageId, Mode, Provenance, Subject};

    fn user(text: &str) -> UserMessage {
        UserMessage {
            id: MessageId::mint(),
            authored_at: Utc.timestamp_opt(0, 0).unwrap(),
            text: text.into(),
            mode: Mode::Sparring.id(),
            attachments: Vec::new(),
        }
    }

    fn reply(text: &str) -> Message {
        Message::Assistant(AssistantMessage {
            id: MessageId::mint(),
            authored_at: Utc.timestamp_opt(0, 0).unwrap(),
            text: text.into(),
            answers: vec![],
            recalled: vec![],
        })
    }

    fn turns(texts: &[&str]) -> Vec<Message> {
        texts.iter().map(|text| Message::User(user(text))).collect()
    }

    fn queries(turns: &[Message], batch: &[UserMessage], window: usize) -> [String; 2] {
        let (batch, window) = recall_queries(turns, batch, window);
        [batch, window]
    }

    #[test]
    fn the_window_is_the_last_n_user_turns_oldest_first() {
        let turns = turns(&["t1", "t2", "t3", "t4", "t5"]);
        assert_eq!(queries(&turns, &[user("current")], 3), ["current", "t3\nt4\nt5"]);
    }

    #[test]
    fn fewer_user_turns_than_the_window_use_all_of_them() {
        assert_eq!(queries(&turns(&["t1", "t2"]), &[user("current")], 4), ["current", "t1\nt2"]);
    }

    #[test]
    fn the_assistants_replies_are_not_part_of_the_window() {
        let turns = vec![Message::User(user("t1")), reply("a1"), Message::User(user("t2")), reply("a2")];
        assert_eq!(queries(&turns, &[user("current")], 4), ["current", "t1\nt2"]);
    }

    #[test]
    fn a_message_that_is_also_in_the_batch_is_excluded_from_the_window() {
        let batch = vec![user("current")];
        let earlier_chunk_of_batch = UserMessage { text: "current, chunked".into(), ..batch[0].clone() };
        let turns = vec![Message::User(user("t1")), Message::User(earlier_chunk_of_batch)];
        assert_eq!(queries(&turns, &batch, 4), ["current", "t1"]);
    }

    #[test]
    fn the_batch_query_joins_every_batch_message_in_order() {
        assert_eq!(queries(&[], &[user("first"), user("second")], 4), ["first\nsecond", ""]);
    }

    #[test]
    fn an_item_in_both_lists_ranks_above_items_in_one_list() {
        assert_eq!(fuse(&[vec!["a", "b"], vec!["c", "b"]], 10), ["b", "a", "c"]);
    }

    #[test]
    fn at_equal_scores_the_item_from_the_earlier_list_ranks_first() {
        assert_eq!(fuse(&[vec!["keyword"], vec!["vector"]], 10), ["keyword", "vector"]);
    }

    #[test]
    fn a_higher_rank_in_one_list_beats_a_lower_rank_in_the_other() {
        assert_eq!(fuse(&[vec!["a", "b", "c"], vec!["d"]], 10), ["a", "d", "b", "c"]);
    }

    #[test]
    fn the_result_has_at_most_limit_items() {
        assert_eq!(fuse(&[vec!["a", "b", "c"], vec!["d", "e"]], 2), ["a", "d"]);
    }

    fn facts(statements: &[&str]) -> Vec<Fact> {
        let fact = |statement: &&str| Fact {
            id: FactId::mint(),
            statement: statement.to_string(),
            subject: Subject::User,
            provenance: Provenance::Asserted,
            valid_from: Utc.timestamp_opt(0, 0).unwrap(),
            valid_to: None,
            thread_id: None,
            message_id: MessageId::mint(),
            embedding: None,
            part: None,
            linked_to: None,
        };
        statements.iter().map(fact).collect()
    }

    #[test]
    fn the_choice_prompt_holds_the_facts_and_the_end_of_each_part_of_the_conversation_that_is_there() {
        let candidates = facts(&["I cycle.", "Mom is Ria."]);
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        assert_eq!(
            choice_prompt(&candidates, "t1\nt2", "Shall I?", "yes", today).input,
            "Today is 2026-12-30.\n\nFacts:\n1. 1970-01-01 · asserted · I cycle.\n2. 1970-01-01 · asserted · Mom is Ria.\n\n\
             Earlier messages of the user:\nt1\nt2\n\nThe assistant's last reply:\nShall I?\n\nNewest message of the user:\nyes"
        );
        let long = format!("start{}?", "é".repeat(CHOICE_CHARS));
        let input = choice_prompt(&candidates, "", "", &long, today).input;
        assert!(!input.contains("Earlier") && !input.contains("reply") && !input.contains("start"));
        assert!(input.ends_with("é?"));
    }

    #[test]
    fn the_chosen_facts_keep_their_ranking() {
        let candidates = facts(&["a", "b", "c"]);
        let names = |reply| {
            chosen(reply, &candidates).map(|facts| facts.into_iter().map(|f| f.statement).collect::<Vec<_>>())
        };
        assert_eq!(names("3, 1"), Some(vec!["a".to_string(), "c".to_string()]));
        assert_eq!(names(" None.\n"), Some(vec![]));
        for unreadable in ["", "Facts 1 and 2", "4", "0", "1, none", "geen"] {
            assert_eq!(names(unreadable), None, "{unreadable}");
        }
    }

    #[test]
    fn no_lists_give_nothing() {
        assert!(fuse::<&str>(&[], 10).is_empty());
    }
}

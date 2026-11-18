//! Recall ranking: the queries Recall searches with and the fusion of its ranked lists (ADR 0015, ADR 0017).

use std::collections::HashMap;
use std::hash::Hash;

use crate::model::{Message, UserMessage};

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

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::model::{AssistantMessage, MessageId, Mode};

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

    #[test]
    fn no_lists_give_nothing() {
        assert!(fuse::<&str>(&[], 10).is_empty());
    }
}

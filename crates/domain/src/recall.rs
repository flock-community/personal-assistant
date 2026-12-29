//! Recall ranking: the queries Recall searches with and the fusion of its ranked lists (ADR 0015, ADR 0017).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::model::{Fact, FactId, Message, UserMessage};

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

/// The Facts of `ranked` that are about what the user says now, in the same order; none when none are. Rank fusion
/// tells which Fact is best, not whether any is good, so this step reads the distances. A Fact stays when it is within
/// `max_distance` of the batch and at most `spread` further than the nearest one; a Fact in `shares_a_word`, the keyword
/// matches of the batch, needs only the first, because an exact name can lie far away (ADR 0017). The earlier turns bring only their
/// nearest Fact, for a batch that names nothing itself ("and the budget?"). Without an embedding of the batch, or of a
/// Fact, there is no distance to judge by, and the Facts stay.
pub fn select(
    ranked: Vec<Fact>,
    shares_a_word: &HashSet<FactId>,
    batch: Option<&[f32]>,
    window: Option<&[f32]>,
    max_distance: f64,
    spread: f64,
) -> Vec<Fact> {
    let Some(batch) = batch else { return ranked };
    let to = |query: &[f32], fact: &Fact| fact.embedding.as_deref().map(|e| cosine_distance(query, e));
    let nearest = |query: &[f32]| ranked.iter().filter_map(|f| to(query, f)).min_by(f64::total_cmp);
    let batch_reach = nearest(batch).map_or(max_distance, |d| max_distance.min(d + spread));
    let window_reach = window.and_then(nearest).filter(|d| *d <= max_distance);
    let stays = |fact: &Fact| {
        to(batch, fact)
            .is_none_or(|d| d <= if shares_a_word.contains(&fact.id) { max_distance } else { batch_reach })
            || window.and_then(|query| to(query, fact)).zip(window_reach).is_some_and(|(d, reach)| d <= reach)
    };
    let kept: Vec<bool> = ranked.iter().map(stays).collect();
    ranked.into_iter().zip(kept).filter_map(|(fact, keep)| keep.then_some(fact)).collect()
}

/// 1 minus the cosine similarity, as sqlite-vec's `vec_distance_cosine` computes it.
pub fn cosine_distance(a: &[f32], b: &[f32]) -> f64 {
    let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
    1.0 - dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::model::{AssistantMessage, MessageId, Mode, Provenance, Subject};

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

    /// A Fact at this angle in degrees, so its distance to a query at another angle is 1 - cos(difference).
    fn at(statement: &str, degrees: Option<f32>) -> Fact {
        Fact {
            id: FactId::mint(),
            statement: statement.into(),
            subject: Subject::User,
            provenance: Provenance::Asserted,
            valid_from: Utc.timestamp_opt(0, 0).unwrap(),
            valid_to: None,
            thread_id: None,
            message_id: MessageId::mint(),
            embedding: degrees.map(angle),
            part: None,
            linked_to: None,
        }
    }

    fn angle(degrees: f32) -> Vec<f32> {
        vec![degrees.to_radians().cos(), degrees.to_radians().sin()]
    }

    fn selected(facts: &[(&str, Option<f32>)], batch: Option<f32>, window: Option<f32>) -> Vec<String> {
        let ranked = facts.iter().map(|(statement, degrees)| at(statement, *degrees)).collect();
        let (batch, window) = (batch.map(angle), window.map(angle));
        select(ranked, &HashSet::new(), batch.as_deref(), window.as_deref(), 0.65, 0.3)
            .into_iter()
            .map(|f| f.statement)
            .collect()
    }

    // cos: 60 degrees is a distance of 0.5, 75 of 0.74, 90 of 1.
    #[test]
    fn a_question_no_fact_is_near_selects_nothing() {
        assert!(selected(&[("a", Some(75.0)), ("b", Some(90.0))], Some(0.0), None).is_empty());
    }

    #[test]
    fn a_near_fact_leaves_out_the_ones_much_further_and_keeps_the_ranking() {
        let facts = [("close", Some(20.0)), ("far", Some(60.0)), ("nearest", Some(5.0))];
        assert_eq!(selected(&facts, Some(0.0), None), ["close", "nearest"]);
    }

    #[test]
    fn a_fact_that_shares_a_word_with_the_batch_needs_only_the_maximum_distance() {
        let ranked = vec![at("nearest", Some(0.0)), at("named", Some(60.0)), at("named, far", Some(75.0))];
        let named = ranked[1..].iter().map(|f| f.id).collect();
        let kept = select(ranked, &named, Some(&angle(0.0)), None, 0.65, 0.3);
        assert_eq!(kept.iter().map(|f| f.statement.as_str()).collect::<Vec<_>>(), ["nearest", "named"]);
    }

    #[test]
    fn without_a_nearer_fact_the_same_distance_is_kept() {
        assert_eq!(selected(&[("far", Some(60.0))], Some(0.0), None), ["far"]);
    }

    #[test]
    fn the_earlier_turns_bring_their_nearest_fact_only() {
        let facts = [("second", Some(185.0)), ("first", Some(181.0))];
        assert_eq!(selected(&facts, Some(0.0), Some(180.0)), ["first"]);
        assert!(selected(&facts, Some(0.0), Some(90.0)).is_empty(), "their nearest Fact is not near");
    }

    #[test]
    fn without_a_distance_nothing_is_left_out() {
        assert_eq!(selected(&[("a", Some(90.0))], None, Some(0.0)), ["a"], "the batch has no embedding");
        assert_eq!(selected(&[("a", None), ("b", Some(90.0))], Some(0.0), None), ["a"], "the Fact has none");
    }

    #[test]
    fn no_lists_give_nothing() {
        assert!(fuse::<&str>(&[], 10).is_empty());
    }
}

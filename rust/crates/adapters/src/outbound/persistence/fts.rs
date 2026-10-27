use std::sync::LazyLock;

use regex::Regex;

// Mirrors how the unicode61 tokenizer reads a Statement when facts_fts indexes it: a run of letters or digits is a
// token, everything else is a separator. Splitting the query the same way keeps a token like "knee's," from becoming
// the quoted phrase "knee's,", which unicode61 reads as the two-token phrase "knee s".
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").expect("valid pattern"));

// FTS5's bm25() sums one score per matched phrase, so an unfiltered function word contributes score of its own,
// drowning out the content words that identify a Fact. These are the function words of English and Dutch, the two
// languages a Statement is written in (ADR 0017).
const STOPWORDS: &[&str] = &[
    // English
    "a", "an", "the", "and", "or", "but", "if", "so", "of", "to", "in", "on", "at", "for", "with", "from",
    "by", "as", "i", "you", "he", "she", "it", "we", "they", "me", "him", "her", "us", "them", "my", "your",
    "his", "its", "our", "their", "this", "that", "these", "those", "what", "which", "who", "whom", "when",
    "where", "why", "how", "am", "is", "are", "was", "were", "be", "been", "being", "do", "does", "did",
    "doing", "done", "have", "has", "had", "having", "can", "could", "will", "would", "shall", "should",
    "may", "might", "must", "not", "no", "nor", "again", "about", "into", "than", "then", "there", "here",
    // Dutch
    "de", "het", "een", "en", "maar", "als", "dan", "van", "voor", "met", "aan", "te", "op", "bij", "door",
    "over", "uit", "naar", "ik", "jij", "je", "u", "hij", "zij", "ze", "wij", "mijn", "jouw", "zijn", "haar",
    "onze", "ons", "hun", "dit", "dat", "deze", "die", "wat", "wie", "hoe", "waar", "wanneer", "ben",
    "waren", "heb", "heeft", "hebben", "hadden", "kan", "moet", "wil", "niet", "geen", "er", "daar", "ook",
];

/// The keyword arm's FTS5 MATCH argument: each content word quoted as its own phrase, OR'd together, so a Fact
/// matches on sharing any one of them. None when the query has no content word, so the caller skips the search.
pub fn to_fts_match_query(query: &str) -> Option<String> {
    let tokens: Vec<String> = TOKEN
        .find_iter(query)
        .map(|token| token.as_str())
        .filter(|token| !STOPWORDS.contains(&token.to_lowercase().as_str()))
        .map(|token| format!("\"{token}\""))
        .collect();
    (!tokens.is_empty()).then(|| tokens.join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::to_fts_match_query;

    fn query(text: &str) -> Option<String> {
        to_fts_match_query(text)
    }

    #[test]
    fn each_word_becomes_its_own_quoted_ored_phrase() {
        assert_eq!(query("house move Amsterdam").as_deref(), Some(r#""house" OR "move" OR "Amsterdam""#));
    }

    #[test]
    fn a_possessives_trailing_punctuation_no_longer_folds_into_the_word() {
        assert_eq!(query("knee's,").as_deref(), Some(r#""knee" OR "s""#));
    }

    #[test]
    fn a_token_that_is_only_punctuation_contributes_no_phrase_of_its_own() {
        assert_eq!(query("move - again ?").as_deref(), Some(r#""move""#));
    }

    #[test]
    fn english_stopwords_are_dropped() {
        assert_eq!(
            query("What did the physio say I should be doing?").as_deref(),
            Some(r#""physio" OR "say""#)
        );
    }

    #[test]
    fn dutch_stopwords_are_dropped() {
        assert_eq!(query("Ja, en het budget?").as_deref(), Some(r#""Ja" OR "budget""#));
    }

    #[test]
    fn a_query_of_only_stopwords_returns_none_not_an_empty_match_argument() {
        assert_eq!(query("What did we do?"), None);
        assert_eq!(query("Wat is het?"), None);
    }

    #[test]
    fn blank_input_returns_none() {
        assert_eq!(query(""), None);
        assert_eq!(query("   "), None);
        assert_eq!(query("? - !"), None);
    }

    #[test]
    fn a_reserved_fts5_keyword_that_is_not_a_stopword_is_still_quoted_not_interpreted() {
        assert_eq!(query("NEAR").as_deref(), Some(r#""NEAR""#));
    }

    #[test]
    fn an_internal_quote_can_never_reach_the_match_argument() {
        assert_eq!(query("\"quoted").as_deref(), Some(r#""quoted""#));
    }

    #[test]
    fn a_column_filters_colon_splits_into_two_independent_words() {
        assert_eq!(query("x:y").as_deref(), Some(r#""x" OR "y""#));
    }
}

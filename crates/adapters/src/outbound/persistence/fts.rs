use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use rust_stemmers::{Algorithm, Stemmer};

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

// A Fact carries no language, so every Statement is indexed with both stemmers, each in its own column, and a query
// word matches a Dutch stem only against Dutch stems and an English one only against English stems (ADR 0062).
static DUTCH: LazyLock<Stemmer> = LazyLock::new(|| Stemmer::create(Algorithm::Dutch));
static ENGLISH: LazyLock<Stemmer> = LazyLock::new(|| Stemmer::create(Algorithm::English));

fn content_words(text: &str) -> impl Iterator<Item = String> + '_ {
    TOKEN
        .find_iter(text)
        .map(|token| token.as_str().to_lowercase())
        .filter(|token| !STOPWORDS.contains(&token.as_str()))
}

// Snowball's Dutch stemmer removes either a plural "en" or a final "s", never both, so "fietsen" stems to "fiets" and
// "fiets" to "fiet". Stemming again until the stem holds brings a root that ends in "s" (fiets, cursus, les) to one
// stem. A stem never grows, so three passes reach the fixed point.
fn dutch_stem(word: &str) -> String {
    let mut stem = word.to_string();
    for _ in 0..3 {
        let next = DUTCH.stem(&stem).into_owned();
        if next == stem {
            break;
        }
        stem = next;
    }
    stem
}

fn english_stem(word: &str) -> String {
    ENGLISH.stem(word).into_owned()
}

fn stem_all(stem: fn(&str) -> String, text: &str) -> String {
    content_words(text).map(|word| stem(&word)).collect::<Vec<_>>().join(" ")
}

/// The Dutch stems of a Statement's content words, for the `stems_nl` column of facts_fts.
pub fn dutch_stems(statement: &str) -> String {
    stem_all(dutch_stem, statement)
}

/// The English stems of a Statement's content words, for the `stems_en` column of facts_fts.
pub fn english_stems(statement: &str) -> String {
    stem_all(english_stem, statement)
}

/// Makes `stems_nl(text)` and `stems_en(text)` callable from SQL, so the migration that builds facts_fts again can
/// stem the Statements already stored.
pub(super) fn register_stem_functions(connection: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    connection.create_scalar_function("stems_nl", 1, flags, |cx| Ok(dutch_stems(&cx.get::<String>(0)?)))?;
    connection.create_scalar_function("stems_en", 1, flags, |cx| Ok(english_stems(&cx.get::<String>(0)?)))
}

/// The keyword arm's FTS5 MATCH argument: each content word as its own quoted phrase against the Statement, and its
/// Dutch and English stems against their columns, all OR'd together, so a Fact matches on sharing any one word in any
/// inflection. An exact word also matches its stems, so it scores above an inflected one. None when the query has no
/// content word, so the caller skips the search.
pub fn to_fts_match_query(query: &str) -> Option<String> {
    let phrases: Vec<String> = content_words(query)
        .flat_map(|word| {
            [
                format!("statement:\"{word}\""),
                format!("stems_nl:\"{}\"", dutch_stem(&word)),
                format!("stems_en:\"{}\"", english_stem(&word)),
            ]
        })
        .collect();
    (!phrases.is_empty()).then(|| phrases.join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::{dutch_stems, english_stems, to_fts_match_query};

    fn query(text: &str) -> Option<String> {
        to_fts_match_query(text)
    }

    fn word(raw: &str, dutch: &str, english: &str) -> String {
        format!(r#"statement:"{raw}" OR stems_nl:"{dutch}" OR stems_en:"{english}""#)
    }

    #[test]
    fn each_word_becomes_a_quoted_phrase_and_two_stem_phrases_all_ored() {
        assert_eq!(
            query("house move Amsterdam"),
            Some(
                [
                    word("house", "hous", "hous"),
                    word("move", "mov", "move"),
                    word("amsterdam", "amsterdam", "amsterdam")
                ]
                .join(" OR ")
            )
        );
    }

    #[test]
    fn a_possessives_trailing_punctuation_no_longer_folds_into_the_word() {
        assert_eq!(query("knee's,"), Some([word("knee", "knee", "knee"), word("s", "s", "s")].join(" OR ")));
    }

    #[test]
    fn a_token_that_is_only_punctuation_contributes_no_phrase_of_its_own() {
        assert_eq!(query("move - again ?"), Some(word("move", "mov", "move")));
    }

    #[test]
    fn english_stopwords_are_dropped() {
        assert_eq!(
            query("What did the physio say I should be doing?"),
            Some([word("physio", "physio", "physio"), word("say", "say", "say")].join(" OR "))
        );
    }

    #[test]
    fn dutch_stopwords_are_dropped() {
        assert_eq!(
            query("Ja, en het budget?"),
            Some([word("ja", "ja", "ja"), word("budget", "budget", "budget")].join(" OR "))
        );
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
        assert_eq!(query("NEAR"), Some(word("near", "near", "near")));
    }

    #[test]
    fn an_internal_quote_can_never_reach_the_match_argument() {
        assert_eq!(query("\"quoted"), Some(word("quoted", "quoted", "quot")));
    }

    #[test]
    fn a_column_filters_colon_splits_into_two_independent_words() {
        assert_eq!(query("x:y"), Some([word("x", "x", "x"), word("y", "y", "y")].join(" OR ")));
    }

    #[test]
    fn dutch_inflections_share_a_dutch_stem() {
        for (one, other) in [
            ("fiets", "fietsen"),
            ("station", "stations"),
            ("vliegen", "vlieg"),
            ("trein", "treinen"),
            ("maand", "maanden"),
            ("nachtdiensten", "nachtdienst"),
            ("buur", "buren"),
            ("les", "lessen"),
            ("fotografiecursus", "fotografiecursussen"),
        ] {
            assert_eq!(dutch_stems(one), dutch_stems(other), "{one} / {other}");
        }
    }

    #[test]
    fn english_inflections_share_an_english_stem() {
        for (one, other) in [
            ("meeting", "meetings"),
            ("insurance", "insurances"),
            ("renews", "renewing"),
            ("dentist", "dentists"),
            ("run", "running"),
            ("kilometres", "kilometre"),
        ] {
            assert_eq!(english_stems(one), english_stems(other), "{one} / {other}");
        }
    }

    #[test]
    fn the_stems_of_a_statement_leave_out_its_stopwords() {
        assert_eq!(
            dutch_stems("Mijn fiets is vorige maand gestolen bij het station."),
            "fiet vorig maand gestol station"
        );
        assert_eq!(english_stems("I signed up for the half marathon."), "sign up half marathon");
    }
}

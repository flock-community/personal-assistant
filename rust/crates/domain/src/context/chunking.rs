use super::TokenCounter;

#[derive(Clone, Copy)]
enum Boundary {
    Paragraph,
    SentenceEnd,
    Word,
}

const BOUNDARIES: [(Boundary, &str); 3] =
    [(Boundary::Paragraph, "\n\n"), (Boundary::SentenceEnd, " "), (Boundary::Word, " ")];

/// Splits `text` into chunks of at most `max` tokens: at paragraphs, then sentence ends, then words, then characters.
pub fn split(text: &str, max: usize, tokens: &dyn TokenCounter) -> Vec<String> {
    split_at_level(text, max, tokens, 0)
}

fn split_at_level(text: &str, max: usize, tokens: &dyn TokenCounter, level: usize) -> Vec<String> {
    if tokens.count(text) <= max {
        return vec![text.to_string()];
    }
    if level == BOUNDARIES.len() {
        return cut(text, max, tokens);
    }
    let (boundary, joiner) = BOUNDARIES[level];
    let mut chunks: Vec<String> = Vec::new();
    for piece in pieces(text, boundary)
        .into_iter()
        .filter(|piece| !is_blank(piece))
        .flat_map(|piece| split_at_level(piece, max, tokens, level + 1))
    {
        match chunks.last_mut() {
            Some(last) => {
                let joined = format!("{last}{joiner}{piece}");
                if tokens.count(&joined) <= max {
                    *last = joined;
                } else {
                    chunks.push(piece);
                }
            }
            None => chunks.push(piece),
        }
    }
    chunks
}

// Whitespace as Java's `\s` reads it, which the chunk boundaries were specified against.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

fn is_blank(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

fn pieces(text: &str, boundary: Boundary) -> Vec<&str> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut result = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        let (at, c) = chars[i];
        let run_end = || {
            let mut j = i;
            while j < chars.len() && is_space(chars[j].1) {
                j += 1;
            }
            j
        };
        let separator_end = match boundary {
            Boundary::Paragraph if c == '\n' => {
                let end = run_end();
                chars[i..end]
                    .iter()
                    .rposition(|(_, c)| *c == '\n')
                    .filter(|last| *last > 0)
                    .map(|last| i + last + 1)
            }
            Boundary::SentenceEnd if is_space(c) && i > 0 && matches!(chars[i - 1].1, '.' | '!' | '?') => {
                Some(run_end())
            }
            Boundary::Word if is_space(c) => Some(run_end()),
            _ => None,
        };
        match separator_end {
            Some(end) => {
                result.push(&text[start..at]);
                start = chars.get(end).map_or(text.len(), |(offset, _)| *offset);
                i = end;
            }
            None => i += 1,
        }
    }
    result.push(&text[start..]);
    result
}

fn cut(text: &str, max: usize, tokens: &dyn TokenCounter) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let ends: Vec<usize> = rest.char_indices().map(|(at, _)| at).skip(1).chain([rest.len()]).collect();
        let length = longest_fitting(rest, &ends, max, tokens);
        let end = ends[length - 1];
        chunks.push(rest[..end].to_string());
        rest = &rest[end..];
    }
    chunks
}

/// Galloping, then binary search over prefixes counted in characters: a longer prefix never has fewer tokens.
/// Probing from the short end keeps each cut proportional to the chunk, not to the rest of the text.
fn longest_fitting(text: &str, ends: &[usize], max: usize, tokens: &dyn TokenCounter) -> usize {
    let fits_prefix = |length: usize| tokens.count(&text[..ends[length - 1]]) <= max;
    let mut fits = 1;
    let mut too_long = 2;
    while too_long <= ends.len() && fits_prefix(too_long) {
        fits = too_long;
        too_long *= 2;
    }
    too_long = too_long.min(ends.len() + 1);
    while too_long - fits > 1 {
        let middle = (fits + too_long) / 2;
        if fits_prefix(middle) {
            fits = middle;
        } else {
            too_long = middle;
        }
    }
    fits
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn chars(text: &str) -> usize {
        text.chars().count()
    }

    #[test]
    fn text_within_the_limit_is_one_chunk() {
        assert_eq!(split("short text", 20, &chars), ["short text"]);
    }

    #[test]
    fn paragraphs_are_packed_together_while_they_fit() {
        assert_eq!(split("aaaa\n\nbbbb\n\ncccc", 10, &chars), ["aaaa\n\nbbbb", "cccc"]);
    }

    #[test]
    fn a_paragraph_over_the_limit_is_split_at_sentence_ends() {
        assert_eq!(
            split("One two. Three four! Five six?", 20, &chars),
            ["One two. Three four!", "Five six?"]
        );
    }

    #[test]
    fn a_sentence_over_the_limit_is_cut_at_the_last_space_that_fits() {
        assert_eq!(split("one two three four", 9, &chars), ["one two", "three", "four"]);
    }

    #[test]
    fn a_word_over_the_limit_is_cut_at_the_limit() {
        assert_eq!(split("abcdefghij", 4, &chars), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn long_text_without_whitespace_is_cut_in_linear_passes() {
        let started = Instant::now();
        assert_eq!(split(&"x".repeat(200_000), 2_000, &chars).len(), 100);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

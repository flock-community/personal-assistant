//! The merge of a Syncthing conflict copy into its note that loses no line (ADR 0104). No model takes part: the result
//! holds every line of the note, in order, and every line only the copy holds. A copy that seems to hold another
//! version of a line of the note is no safe merge, because only the user knows which version to keep.

use std::collections::HashSet;

/// Two lines this alike, from 0 to 1, count as versions of one line.
const ALIKE: f64 = 0.5;
/// The most lines compared, of the note times those of the copy.
const MAX_CELLS: usize = 16_000_000;

/// The note with the lines only the copy holds put in, each where the copy has it. Equal to `note` when the copy adds
/// nothing. None when the merge is not safe: the frontmatter differs, the copy changed or moved a line of the note, or
/// it adds the fence of a code block.
pub fn merge_copy(note: &str, copy: &str) -> Option<String> {
    let ours: Vec<&str> = note.split_inclusive('\n').collect();
    let theirs: Vec<&str> = copy.lines().collect();
    let keys: Vec<&str> = ours.iter().map(|line| line.trim_end_matches(['\n', '\r'])).collect();
    if frontmatter(&keys) != frontmatter(&theirs) || keys.len().saturating_mul(theirs.len()) > MAX_CELLS {
        return None;
    }
    let (kept, added) = compare(&keys, &theirs);
    let only_ours: Vec<&str> = (0..keys.len()).filter(|at| !kept[*at]).map(|at| keys[at]).collect();
    let only_theirs: Vec<&str> = added.iter().map(|(_, at)| theirs[*at]).filter(|l| says(l)).collect();
    let known: HashSet<&str> = keys.iter().map(|line| line.trim()).collect();
    let versions: Vec<HashSet<(char, char)>> = only_ours.iter().map(|line| pairs(line)).collect();
    for line in &only_theirs {
        let theirs = pairs(line);
        if line.trim_start().starts_with("```")
            || line.trim_start().starts_with("~~~")
            || known.contains(line.trim())
            || only_ours.iter().zip(&versions).any(|(mine, ours)| alike(mine, line, ours, &theirs))
        {
            return None;
        }
    }
    if only_theirs.is_empty() {
        return Some(note.to_string());
    }
    let end = if note.contains("\r\n") { "\r\n" } else { "\n" };
    let mut merged = String::with_capacity(note.len() + copy.len());
    let mut added = added.into_iter().peekable();
    for at in 0..=ours.len() {
        while let Some((_, line)) = added.next_if(|(before, _)| *before == at) {
            if !merged.is_empty() && !merged.ends_with('\n') {
                merged.push_str(end);
            }
            merged.push_str(theirs[line]);
            merged.push_str(end);
        }
        if let Some(line) = ours.get(at) {
            merged.push_str(line);
        }
    }
    if !note.ends_with('\n') && !copy.ends_with('\n') && merged.ends_with(end) {
        merged.truncate(merged.len() - end.len());
    }
    Some(merged)
}

/// Which lines of `ours` both hold, and the lines only `theirs` holds, each with the line of `ours` it goes before. Where
/// both have lines of their own in one place, those of `ours` come first.
fn compare(ours: &[&str], theirs: &[&str]) -> (Vec<bool>, Vec<(usize, usize)>) {
    let width = theirs.len() + 1;
    // longest[i * width + j]: how many lines ours[i..] and theirs[j..] share, in order.
    let mut longest = vec![0u32; (ours.len() + 1) * width];
    for i in (0..ours.len()).rev() {
        for j in (0..theirs.len()).rev() {
            longest[i * width + j] = if ours[i] == theirs[j] {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut kept = vec![false; ours.len()];
    let mut added = Vec::new();
    while j < theirs.len() {
        if i < ours.len() && ours[i] == theirs[j] {
            kept[i] = true;
            (i, j) = (i + 1, j + 1);
        } else if i < ours.len() && longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            i += 1;
        } else {
            added.push((i, j));
            j += 1;
        }
    }
    (kept, added)
}

/// The lines of the YAML block a note starts with, empty when it has none.
fn frontmatter<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    if lines.first().is_none_or(|first| first.trim_end() != "---") {
        return &[];
    }
    let end = lines[1..].iter().position(|line| line.trim_end() == "---").map_or(lines.len(), |at| at + 2);
    &lines[..end]
}

/// Whether the line says something: a blank line, a rule or an empty list item holds nothing to lose.
fn says(line: &str) -> bool {
    line.chars().any(|c| !c.is_whitespace() && !"-*_#>".contains(c))
}

/// What the line says, without the mark of a list item, a checkbox, a heading or a quote.
fn said(line: &str) -> String {
    let line = line.trim().trim_start_matches(['-', '*', '+', '#', '>', ' ']);
    let line = match line.as_bytes() {
        [b'[', _, b']', ..] => &line[3..],
        _ => line,
    };
    line.trim().to_lowercase()
}

fn pairs(line: &str) -> HashSet<(char, char)> {
    let said = said(line);
    said.chars().zip(said.chars().skip(1)).collect()
}

/// Whether two lines look like versions of one: one starts with the other, or they share many pairs of characters.
fn alike(one: &str, other: &str, ones: &HashSet<(char, char)>, others: &HashSet<(char, char)>) -> bool {
    let (one, other) = (said(one), said(other));
    if one.is_empty() || other.is_empty() {
        return false;
    }
    let shared = ones.intersection(others).count() as f64;
    one.starts_with(&other)
        || other.starts_with(&one)
        || 2.0 * shared / (ones.len() + others.len()).max(1) as f64 >= ALIKE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_each_device_added_are_all_kept_those_of_the_note_first() {
        assert_eq!(
            merge_copy("# Friday\n- Buy milk\n- Called the garage\n", "# Friday\n- Buy milk\n- Ran 5 km\n")
                .unwrap(),
            "# Friday\n- Buy milk\n- Called the garage\n- Ran 5 km\n"
        );
        assert_eq!(merge_copy("a one\nc three", "a one\nb two\nc three").unwrap(), "a one\nb two\nc three");
        assert_eq!(merge_copy("a one", "a one\nb two").unwrap(), "a one\nb two");
        assert_eq!(merge_copy("a one\r\n", "a one\r\nb two\r\n").unwrap(), "a one\r\nb two\r\n");
    }

    #[test]
    fn a_copy_that_adds_nothing_leaves_the_note_as_it_is() {
        assert_eq!(merge_copy("a one\nb two\n", "a one\n\n").unwrap(), "a one\nb two\n");
        assert_eq!(merge_copy("same", "same").unwrap(), "same");
    }

    #[test]
    fn two_versions_of_one_line_are_left_to_the_user() {
        for (note, copy) in [
            ("- [ ] Call the notary\n", "- [x] Call the notary\n"),
            ("The offer is 300 thousand.\n", "The offer is 310 thousand.\n"),
            ("- Call mum\n", "- Call mum tomorrow at five\n"),
            ("- Rent is 900\n\nother text\n", "other text\n\n- Rent is 950\n"),
        ] {
            assert_eq!(merge_copy(note, copy), None, "{copy}");
        }
    }

    #[test]
    fn a_moved_line_another_frontmatter_and_a_code_fence_are_left_to_the_user() {
        assert_eq!(merge_copy("alpha beta\ngamma delta\n", "gamma delta\nalpha beta\n"), None);
        assert_eq!(merge_copy("---\nmood: 3\n---\ntext\n", "---\nmood: 4\n---\ntext\n"), None);
        assert_eq!(merge_copy("text\n", "---\ntags: x\n---\ntext\n"), None);
        assert_eq!(merge_copy("text\n", "text\n```\nlet x = 1;\n```\n"), None);
    }

    #[test]
    fn whatever_is_merged_holds_every_line_of_both_in_the_order_of_the_note() {
        let words = ["garage", "", "milk 2L", "zebra!", "- x", "---", "quote", "> hmm ok", "1234567"];
        let mut seed = 7usize;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 2_147_483_648;
            (seed >> 8) % n
        };
        let mut merged_some = 0;
        for _ in 0..3_000 {
            let mut text = || (0..next(7)).map(|_| words[next(words.len())]).collect::<Vec<_>>().join("\n");
            let (note, copy) = (text(), text());
            let Some(merged) = merge_copy(&note, &copy) else { continue };
            merged_some += usize::from(merged != note);
            let mut left = merged.lines();
            for line in note.lines() {
                assert!(left.any(|l| l == line), "{note:?} + {copy:?} = {merged:?}");
            }
            for line in copy.lines().filter(|l| says(l)) {
                let count = |text: &str| text.lines().filter(|l| *l == line).count();
                assert!(count(&merged) >= count(&copy), "{note:?} + {copy:?} = {merged:?}");
            }
            for line in merged.lines() {
                assert!(note.lines().chain(copy.lines()).any(|l| l == line), "{merged:?}");
            }
        }
        assert!(merged_some > 50, "{merged_some}");
    }
}

//! Which days and amounts a text of the model may name. The user decides on them, so one stays only when the items the
//! Matter is about hold it, in some form. The client shows the due day itself.

use std::collections::HashSet;
use std::sync::LazyLock;

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use regex::Regex;

static ISO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{4})-(\d{2})-(\d{2})\b").expect("valid pattern"));
const MONTH: &str = "(jan(?:uary|uari)?|feb(?:ruary|ruari)?|mar(?:ch)?|maart|mrt|apr(?:il)?|may|mei|june?|juni|july?|juli|\
aug(?:ust|ustus)?|sept?(?:ember)?|oct(?:ober)?|okt(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
/// One day of a month, or several: "13", "13, 14 or 15", "13-15".
const DAYS: &str = r"(\d{1,2}(?:st|nd|rd|th|e)?(?:(?:, ?| ?[-–/&] ?| (?:or|and|to|of|en|tot|t/m) )\d{1,2}(?:st|nd|rd|th|e)?)*)";
static DAY_MONTH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)\b{DAYS}(?: of)? {MONTH}\b")).expect("valid pattern"));
static MONTH_DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)\b{MONTH}\.? {DAYS}\b")).expect("valid pattern"));
static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d{1,2})[a-z]{0,2}(?: ?[-–] ?| (?:to|tot|t/m) )(\d{1,2})").expect("valid pattern")
});
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{1,2}").expect("valid pattern"));
/// How long ago something was. The items hold since when a Task is late, not when someone said something.
static AGO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:ago|geleden)\b").expect("valid pattern"));
static ORDINAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})(?:st|nd|rd|th)\b").expect("valid pattern"));
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{L}+").expect("valid pattern"));
static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[€$£]\s?(\d[\d.,]*)|(\d[\d.,]*)\s?(?:[€$£]|(?:euros?|eur|dollars?|pounds?)\b)")
        .expect("valid pattern")
});
static FIGURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d.,]*").expect("valid pattern"));
/// The number the prompt gives an item. The user never sees it.
static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bitems? \d").expect("valid pattern"));
/// The end of a sentence, with the space after it.
static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.!?]\s+").expect("valid pattern"));

/// The days a text names, each in the form it has there.
#[derive(Debug, Default)]
struct Named {
    full: HashSet<NaiveDate>,
    /// Day and month.
    dates: HashSet<(u32, u32)>,
    ordinals: HashSet<u32>,
    weekdays: HashSet<Weekday>,
    /// Days from today.
    relative: HashSet<i64>,
}

/// Each day of a list, and all days of a range.
fn listed(days: &str) -> Vec<u32> {
    let number = |text: &str| text.parse::<u32>().unwrap_or(0);
    let named = NUMBER.find_iter(days).map(|day| number(day.as_str()));
    named.chain(RANGE.captures_iter(days).flat_map(|c| number(&c[1])..=number(&c[2]))).collect()
}

fn month(name: &str) -> Option<u32> {
    let start: String = name.to_lowercase().chars().take(3).collect();
    Some(match start.as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" | "maa" | "mrt" => 3,
        "apr" => 4,
        "may" | "mei" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" | "okt" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    })
}

fn weekday(word: &str) -> Option<Weekday> {
    // A short form counts only with a capital, so "sat" is not a day.
    Some(match word {
        "Mon" => Weekday::Mon,
        "Tue" => Weekday::Tue,
        "Wed" => Weekday::Wed,
        "Thu" => Weekday::Thu,
        "Fri" => Weekday::Fri,
        "Sat" => Weekday::Sat,
        "Sun" => Weekday::Sun,
        _ => match word.to_lowercase().trim_end_matches('s') {
            "monday" | "maandag" => Weekday::Mon,
            "tuesday" | "dinsdag" => Weekday::Tue,
            "wednesday" | "woensdag" => Weekday::Wed,
            "thursday" | "donderdag" => Weekday::Thu,
            "friday" | "vrijdag" => Weekday::Fri,
            "saturday" | "zaterdag" => Weekday::Sat,
            "sunday" | "zondag" => Weekday::Sun,
            _ => return None,
        },
    })
}

fn relative(word: &str) -> Option<i64> {
    Some(match word.to_lowercase().as_str() {
        "today" | "tonight" | "vandaag" | "vanavond" => 0,
        "tomorrow" | "morgen" => 1,
        "overmorgen" => 2,
        "yesterday" | "gisteren" => -1,
        _ => return None,
    })
}

fn named(text: &str) -> Named {
    let mut found = Named::default();
    let number = |text: &str| text.parse::<u32>().unwrap_or(0);
    for iso in ISO.captures_iter(text) {
        found.full.extend(NaiveDate::from_ymd_opt(
            number(&iso[1]).cast_signed(),
            number(&iso[2]),
            number(&iso[3]),
        ));
    }
    let day_month = DAY_MONTH.captures_iter(text).map(|c| (listed(&c[1]), month(&c[2])));
    let month_day = MONTH_DAY.captures_iter(text).map(|c| (listed(&c[2]), month(&c[1])));
    for (days, month) in day_month.chain(month_day) {
        found.dates.extend(days.into_iter().filter_map(|day| Some((day, month?))));
    }
    found.ordinals.extend(ORDINAL.captures_iter(text).map(|c| number(&c[1])));
    for word in WORD.find_iter(text) {
        found.weekdays.extend(weekday(word.as_str()));
        found.relative.extend(relative(word.as_str()));
    }
    found
}

/// "2,400", "2.400" and "2400.00" are one amount.
fn figure(text: &str) -> String {
    let text = text.trim_end_matches(['.', ',']);
    let whole = match text.rfind(['.', ',']) {
        Some(at) if text.len() - at == 3 => (&text[..at], text[at + 1..].trim_end_matches('0')),
        _ => (text, ""),
    };
    let digits: String = whole.0.chars().filter(char::is_ascii_digit).collect();
    if whole.1.is_empty() { digits } else { format!("{digits}.{}", whole.1) }
}

/// What the items of one Matter say, to hold the model's texts against.
pub(super) struct Ground {
    days: Named,
    figures: HashSet<String>,
    ago: bool,
    numbered: bool,
    foreign: bool,
}

/// Letters of another script than the Latin one.
fn foreign(text: &str) -> bool {
    text.chars().any(|c| c.is_alphabetic() && c > '\u{24f}' && !('\u{1e00}'..='\u{1eff}').contains(&c))
}

impl Ground {
    pub(super) fn new(items: &str, today: NaiveDate) -> Self {
        let mut days = named(items);
        let near = |(day, month): (u32, u32)| {
            (-1..=1)
                .filter_map(|year| NaiveDate::from_ymd_opt(today.year() + year, month, day))
                .min_by_key(|date| (*date - today).num_days().abs())
        };
        let mut full = days.full.clone();
        full.extend(days.dates.iter().copied().filter_map(near));
        full.extend(days.relative.iter().map(|days| today + Duration::days(*days)));
        // A weekday is the last one or the next one.
        full.extend(
            (-7..=7)
                .map(|days| today + Duration::days(days))
                .filter(|date| days.weekdays.contains(&date.weekday())),
        );
        for date in &full {
            days.dates.insert((date.day(), date.month()));
            days.ordinals.insert(date.day());
            days.weekdays.insert(date.weekday());
            days.relative.insert((*date - today).num_days());
        }
        days.full = full;
        Self {
            days,
            figures: FIGURE.find_iter(items).map(|found| figure(found.as_str())).collect(),
            ago: AGO.is_match(items),
            numbered: ITEM.is_match(items),
            foreign: foreign(items),
        }
    }

    /// The text names no day and no amount that the items do not hold, no number of an item, and is in no script they do not use.
    pub(super) fn holds(&self, text: &str) -> bool {
        let said = named(text);
        said.full.is_subset(&self.days.full)
            && said.dates.is_subset(&self.days.dates)
            && said.ordinals.is_subset(&self.days.ordinals)
            && said.weekdays.is_subset(&self.days.weekdays)
            && said.relative.is_subset(&self.days.relative)
            && (self.ago || !AGO.is_match(text))
            && (self.numbered || !ITEM.is_match(text))
            && AMOUNT
                .captures_iter(text)
                .filter_map(|found| found.get(1).or(found.get(2)))
                .all(|found| self.figures.contains(&figure(found.as_str())))
            && self.readable(text)
    }

    pub(super) fn readable(&self, text: &str) -> bool {
        self.foreign || !foreign(text)
    }

    /// The sentences of the text that hold up.
    pub(super) fn keep(&self, text: &str) -> String {
        let mut kept = Vec::new();
        let mut from = 0;
        for end in END.find_iter(text).map(|end| end.end()).chain([text.len()]) {
            let sentence = text[from..end].trim();
            if !sentence.is_empty() && self.holds(sentence) {
                kept.push(sentence);
            }
            from = end;
        }
        kept.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Friday.
    fn ground(items: &str) -> Ground {
        Ground::new(items, "2027-01-01".parse().unwrap())
    }

    #[test]
    fn a_day_the_items_do_not_hold_takes_its_sentence_with_it() {
        let quote =
            ground("from Vos Bouw · Fri · Asks whether the quote of 40,000 euro is approved, before Monday.");

        assert_eq!(
            quote.keep("Vos asks for a yes. It ends on maandag (20 januari). The price is 40.000 euro."),
            "Vos asks for a yes. The price is 40.000 euro."
        );
        assert!(!quote.holds("De deadline is morgen."));
        assert!(quote.holds("It has to be in before Monday 4 January."));
    }

    #[test]
    fn a_due_day_may_be_said_in_any_form() {
        let task = ground("Answer Sam · due 2027-01-02");

        for right in
            ["tomorrow", "morgen", "Saturday", "op zaterdag", "2 January", "January 2nd", "2027-01-02"]
        {
            assert!(task.holds(right), "{right}");
        }
        for wrong in ["today", "Friday", "zondag", "3 januari", "the 5th", "2027-01-03"] {
            assert!(!task.holds(wrong), "{wrong}");
        }
        assert!(task.holds("He sat down in the sun for 3 weeks"));
    }

    #[test]
    fn every_day_of_a_list_or_a_range_counts() {
        let list = ground("Which evening suits you, 13 or 14 January?");
        assert!(
            list.holds("13 January is earlier") && list.holds("the 14th") && list.holds("13 or 14 January")
        );
        assert!(!list.holds("15 January"));

        let range = ground("Away from 3 to 6 March, or April 10-12");
        assert!(range.holds("5 March") && range.holds("11 april"));
        assert!(!range.holds("7 March") && !range.holds("5 April"));
    }

    #[test]
    fn how_long_ago_something_was_has_to_be_in_the_items() {
        let late = "Petra promised the contract · due 2026-12-28 overdue by 4 days";
        assert!(!ground(late).holds("Petra promised it four days ago."));
        assert!(ground(late).holds("It is four days late."));
        assert!(ground("Petra wrote two days ago").holds("Petra wrote two days ago."));
    }

    #[test]
    fn an_amount_or_an_item_number_the_items_do_not_hold_is_left_out() {
        let hotels = ground("Alfama is 140 euro a night, Graça 95,50 euro. The deposit is 2,400 euro.");
        for right in ["€140", "140€ a night", "95.50 euro", "€ 2.400", "2400 EUR", "3 nights"] {
            assert!(hotels.holds(right), "{right}");
        }
        for wrong in ["The 15 € nightly saving", "€45", "2,500 euro", "Item 14 asks the same"] {
            assert!(!hotels.holds(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_script_the_items_do_not_use_is_not_readable() {
        assert!(!ground("Tell Ravi").readable("Bel 打电话"));
        assert!(ground("Café Zoë").readable("Één crème brûlée"));
        assert!(ground("Напиши Ире").readable("Написать"));
    }
}

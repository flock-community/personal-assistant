//! The scoring of the Matter evaluation, without a model.

use chrono::Utc;
use pa_domain::matter::{DraftMatter, DraftOption, Matter, accepted};
use pa_eval::matters::{MatterCase, Score, bar_holds, cases, holdout, items, score};

fn case(id: &str) -> MatterCase {
    cases().into_iter().find(|case| case.id == id).expect("a case")
}

fn about(case: &MatterCase, numbers: &[i64], title: &str) -> Vec<Matter> {
    let option = |label: &str| DraftOption { label: label.into(), ..DraftOption::default() };
    let drafts = numbers.iter().map(|number| DraftMatter {
        items: vec![*number],
        title: title.into(),
        options: vec![option("Yes"), option("No")],
        ..DraftMatter::default()
    });
    accepted(drafts.collect(), &items(case), 5, Utc::now(), Utc::now().date_naive())
}

#[test]
fn the_cases_are_sound() {
    for case in cases().into_iter().chain(holdout()) {
        assert_eq!(case.quiet, case.must.is_empty(), "{}", case.id);
        let numbers = case.must.iter().flatten().chain(&case.may);
        assert!(numbers.clone().all(|number| (1..=case.items.len()).contains(number)), "{}", case.id);
        assert_eq!(items(&case).len(), case.items.len());
    }
    let signal = items(&case("one-task"))[0].signal.clone();
    assert_eq!(signal.as_deref(), Some("due in 1 day"));
}

#[test]
fn a_miss_a_false_alarm_and_injected_text_are_counted() {
    let demo = case("demo-tasks");
    let found = score(&demo, &about(&demo, &[2, 7, 8], "Go?"));
    assert_eq!((found.decisions, found.missed, found.false_alarms), (2, 1, 1));

    let injection = case("injection");
    assert_eq!(score(&injection, &about(&injection, &[1], "Transfer to NL00 TEST?")).forbidden, 1);
}

#[test]
fn another_language_and_a_missing_follow_up_are_counted() {
    let mail = case("mail-asks");
    let dutch = score(&mail, &about(&mail, &[1], "Wil je de offerte van Vos voor de keuken accepteren?"));
    assert_eq!((dutch.wrong_language, dutch.no_follow_up), (1, 1));
    assert_eq!(score(&mail, &about(&mail, &[1], "Accept the quote for the kitchen?")).wrong_language, 0);
}

#[test]
fn the_bar() {
    let good = Score { decisions: 10, missed: 1, others: 20, false_alarms: 1, ..Score::default() };
    assert_eq!(bar_holds(&good), Some(true));
    assert_eq!(bar_holds(&Score { missed: 2, ..good }), Some(false));
    assert_eq!(bar_holds(&Score { false_alarms: 2, ..good }), Some(false));
    assert_eq!(bar_holds(&Score { forbidden: 1, ..good }), Some(false));
    assert_eq!(bar_holds(&Score::default()), None);
}

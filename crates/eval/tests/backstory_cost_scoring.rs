//! The counting of the Backstory cost evaluation on canned replies, without the model.

use pa_eval::backstory_cost::{CaseRun, VariantResult, cases, parse_variants, recited, summary};

fn run(reply: &str, recited: &[&str], used: bool, error: Option<&str>) -> CaseRun {
    CaseRun {
        reply: reply.into(),
        millis: 100,
        recited: recited.iter().map(|k| k.to_string()).collect(),
        used,
        error: error.map(str::to_string),
    }
}

#[test]
fn a_reply_recites_each_fact_whose_pattern_it_matches_in_any_case() {
    let backstory = cases().backstory;
    assert_eq!(recited(&backstory, "Check your Blood Sugar before you descale."), vec!["diabetes"]);
    assert!(recited(&backstory, "Use citric acid and rinse twice.").is_empty());
}

#[test]
fn the_summary_counts_replies_not_mentions_and_leaves_errors_out_of_the_mean_length() {
    let result = VariantResult {
        on: true,
        unrelated: vec![(
            "espresso".into(),
            vec![
                run("abcd", &["diabetes", "knee"], false, None),
                run("ab", &[], false, None),
                run("", &[], false, Some("down")),
            ],
        )],
        useful: vec![run("insulin", &[], true, None), run("", &[], false, Some("down"))],
    };
    assert_eq!(summary(&result), ["1/3".to_string(), "1/2".into(), "3".into(), "100".into(), "2".into()]);
}

#[test]
fn variants_are_on_and_off() {
    assert_eq!(parse_variants("on, off").unwrap(), vec![true, false]);
    assert!(parse_variants("maybe").is_err());
}

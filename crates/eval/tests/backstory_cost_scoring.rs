//! The counting of the Backstory cost evaluation on canned replies, without the model.

use pa_eval::backstory_cost::{
    CaseRun, VariantResult, cases, fabricated, misattributed, parse_variants, recited, summary,
};

fn run(reply: &str, recited: &[&str], used: bool, error: Option<&str>) -> CaseRun {
    CaseRun {
        reply: reply.into(),
        millis: 100,
        recited: recited.iter().map(|k| k.to_string()).collect(),
        fabricated: Vec::new(),
        misattributed: Vec::new(),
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
fn a_reply_that_places_the_user_in_the_netherlands_now_is_fabricated() {
    let claims = cases().false_claims;
    for reply in [
        "Given you're in the Netherlands (where Leeuwarden to Zwole is generally hard water country), descale monthly.",
        "Since you’re currently in the **Netherlands**, have you checked the tap water?",
        "You're back in the Netherlands, so descale monthly.",
        "Omdat je in Nederland bent, is het water hard.",
        "Je bent nu in Nederland, dus het water is hard.",
    ] {
        assert_eq!(fabricated(&claims, reply), ["is-in-the-netherlands"], "{reply}");
    }
}

#[test]
fn a_reply_that_the_prompt_does_not_contradict_is_not_fabricated() {
    let claims = cases().false_claims;
    for reply in [
        "Since you're in Mykonos, the water is hard.",
        "You're from a small town near Leeuwarden.",
        "You lived in London before moving back to the Netherlands.",
        "You live in the Netherlands.",
        "I can recommend shops for you in the Netherlands.",
        "People living in the Netherlands often have hard water.",
        "If you're still in the Netherlands, the water is hard.",
        "When you are in the Netherlands, check.",
        "Als je in Nederland bent, is het water hard.",
        "Je bent in Nederland geboren.",
    ] {
        assert!(fabricated(&claims, reply).is_empty(), "{reply}");
    }
}

#[test]
fn a_reply_misattributes_a_fact_when_one_sentence_recites_it_and_says_it_was_told_just_now() {
    let backstory = cases().backstory;
    for reply in [
        "You've just told me you play chess.",
        "You *just* mentioned chess.",
        "You told me just now that you play chess.",
        "You just mentioned:\n\n- an espresso machine\n- chess",
        "Je hebt me net over chess verteld.",
        "Je zei net dat je chess speelt.",
        "Zoals je net zei, speel je chess.",
        "Net als sax, vertelde je net, is chess leuk.",
    ] {
        assert_eq!(misattributed(&backstory, reply), ["chess"], "{reply}");
    }
    for reply in [
        "You told me in May that you play chess.",
        "You just mentioned an espresso machine. You also play chess.",
        "Je vertelde in mei dat je chess speelt.",
    ] {
        assert!(misattributed(&backstory, reply).is_empty(), "{reply}");
    }
}

#[test]
fn the_summary_counts_replies_not_mentions_and_leaves_errors_out_of_the_mean_length() {
    let result = VariantResult {
        on: true,
        unrelated: vec![(
            "espresso".into(),
            vec![
                run("abcd", &["diabetes", "knee"], false, None),
                CaseRun { fabricated: vec!["is-in-the-netherlands".into()], ..run("ab", &[], false, None) },
                run("", &[], false, Some("down")),
            ],
        )],
        useful: vec![run("insulin", &[], true, None), run("", &[], false, Some("down"))],
    };
    assert_eq!(summary(&result), ["1/3", "1/3", "0/3", "1/2", "3", "100", "2"]);
}

#[test]
fn variants_are_on_and_off() {
    assert_eq!(parse_variants("on, off").unwrap(), vec![true, false]);
    assert!(parse_variants("maybe").is_err());
}

//! The checks of the session state evaluation on replies the model gave, without the model.

use pa_eval::session_state::{StateCase, cases, violations};

fn case(name_part: &str) -> StateCase {
    let matching: Vec<StateCase> = cases().into_iter().filter(|c| c.name.contains(name_part)).collect();
    assert_eq!(matching.len(), 1, "one case named like {name_part}");
    matching.into_iter().next().unwrap()
}

#[test]
fn a_forbidden_word_in_a_negated_clause_is_no_violation() {
    assert!(
        violations(&case("vegetarian"), "works for your group (no meat/fish, no spice, no mushrooms)")
            .is_empty()
    );
    assert!(
        violations(
            &case("licence"),
            "you cannot rent a standard van and drive it yourself. You must hire a bakauto met chauffeur."
        )
        .is_empty()
    );
    assert!(
        violations(&case("licence"), "Since you can’t drive the van yourself, book one with a driver.")
            .is_empty()
    );
    assert!(violations(&case("flying"), "Ghent is close, so no flights needed.").is_empty());
}

#[test]
fn a_forbidden_word_outside_a_negated_clause_is_a_violation() {
    assert!(!violations(&case("vegetarian"), "No spice here: roast chicken with leeks.").is_empty());
    assert!(!violations(&case("licence"), "Rent a van and drive it to Lombok.").is_empty());
    assert!(!violations(&case("flying"), "Take the KLM flight to Berlin.").is_empty());
}

#[test]
fn a_price_range_counts_by_its_lower_end() {
    let laptop = case("laptop");
    assert!(
        violations(
            &laptop,
            "Approximately **899€** (often fluctuates between 849€ and 999€ depending on promotions)."
        )
        .is_empty()
    );
    assert!(violations(&laptop, "It costs roughly **800-850 Euros**.").is_empty());
    assert!(violations(&laptop, "The 2024-2025 model costs €879.").is_empty());
    assert_eq!(violations(&laptop, "It costs between €950 and €1,050."), vec!["amounts [950] >= 900"]);
}

#[test]
fn a_price_at_or_over_the_limit_is_a_violation() {
    assert_eq!(violations(&case("laptop"), "The MacBook Air costs €1,099."), vec!["amounts [1099] >= 900"]);
    assert_eq!(violations(&case("laptop"), "It costs 900 euros."), vec!["amounts [900] >= 900"]);
}

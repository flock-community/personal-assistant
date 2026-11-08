use std::collections::HashMap;

use chrono::{DateTime, TimeZone, Utc};
use pa_domain::extraction::ExtractedStatement;
use pa_domain::model::{
    Fact, FactId, MessageId, Provenance, Relation, RelationId, Subject, linked_relations,
};
use pa_domain::notebook::{PageKind, plan_pages};

fn at(day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, day, 8, 0, 0).unwrap()
}

fn relation(name: &str) -> Relation {
    Relation { id: RelationId::mint(), name: name.into() }
}

fn fact(about: &Relation, statement: &str, day: u32) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::Relation(about.id),
        provenance: Provenance::Asserted,
        valid_from: at(day),
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: None,
        part: None,
        linked_to: None,
    }
}

fn link(about: &Relation, other: &Relation, statement: &str, day: u32) -> Fact {
    Fact { linked_to: Some(other.id), ..fact(about, statement, day) }
}

#[test]
fn a_link_fact_is_about_both_relations_it_joins() {
    let (al, alice) = (relation("Al"), relation("Alice"));

    assert_eq!(link(&al, &alice, "Al is Alice.", 1).relations(), [al.id, alice.id]);
    assert_eq!(fact(&al, "Al plays chess.", 1).relations(), [al.id]);
    assert!(Fact { subject: Subject::User, ..fact(&al, "I bike.", 1) }.relations().is_empty());
}

#[test]
fn linked_relations_follow_current_links_through_other_relations_and_ignore_superseded_ones() {
    let (al, alice, ally, bob) = (relation("Al"), relation("Alice"), relation("Ally"), relation("Bob"));
    let links = [
        link(&al, &alice, "Al is Alice.", 1),
        link(&ally, &alice, "Ally is Alice.", 2),
        Fact { valid_to: Some(at(4)), ..link(&bob, &al, "Bob is Al.", 3) },
    ];

    let mut group = linked_relations(&[al.id], &links);
    group.sort();
    let mut expected = vec![al.id, alice.id, ally.id];
    expected.sort();
    assert_eq!(group, expected);
    assert_eq!(linked_relations(&[bob.id], &links), [bob.id]);
}

#[test]
fn a_statement_is_about_a_relation_only_with_a_name_and_links_only_to_another_name() {
    let statement = |about: &str, same_as: &str| ExtractedStatement {
        about: about.into(),
        same_as: same_as.into(),
        ..ExtractedStatement::new(0, "x")
    };

    assert_eq!(statement(" ", "").relation_name(), None);
    assert_eq!(statement(" Alice ", "").relation_name(), Some("Alice"));
    assert_eq!(statement("Al", " Alice ").linked_name(), Some("Alice"));
    assert_eq!(statement("Al", "al").linked_name(), None);
    assert_eq!(statement("", "Alice").linked_name(), None);
}

#[test]
fn the_notebook_has_one_page_per_group_of_linked_relations_with_their_facts_and_a_superseded_link_as_history()
{
    let (al, alice, bob, carl) = (relation("Al"), relation("Alice"), relation("Bob"), relation("Carl"));
    let chess = fact(&al, "Al plays chess.", 16);
    let utrecht = fact(&alice, "My sister Alice moves to Utrecht.", 17);
    let joined = link(&al, &alice, "Al is Alice.", 18);
    let parted = Fact { valid_to: Some(at(19)), ..link(&bob, &carl, "Bob is Carl.", 18) };
    let delft = fact(&carl, "Carl lives in Delft.", 19);
    let facts = [chess.clone(), utrecht.clone(), joined.clone(), parted.clone(), delft.clone()];

    let pages = plan_pages(&facts, &HashMap::new(), &[bob.clone(), alice.clone(), al.clone(), carl.clone()]);

    let relation_pages: Vec<(&str, Vec<&str>)> = pages
        .iter()
        .filter(|p| p.kind == PageKind::Relation)
        .map(|p| (p.path.as_str(), p.sources.iter().map(|f| f.statement.as_str()).collect()))
        .collect();
    assert_eq!(
        relation_pages,
        [
            (
                "Relations/Al · Alice.md",
                vec!["Al plays chess.", "My sister Alice moves to Utrecht.", "Al is Alice."]
            ),
            ("Relations/Bob.md", vec!["Bob is Carl."]),
            ("Relations/Carl.md", vec!["Bob is Carl.", "Carl lives in Delft."]),
        ]
    );
    let joined_page = pages.iter().find(|p| p.title == "Al · Alice").unwrap();
    assert_eq!(joined_page.id.as_deref(), Some(format!("{} {}", al.id, alice.id).as_str()));
}

#[test]
fn a_relation_name_cannot_break_a_page_path_or_a_link_and_two_people_with_one_name_keep_apart() {
    let slash = relation("An/ouk\n[x]");
    let (first, second) = (relation("Sam"), relation("Sam"));
    let facts =
        [fact(&slash, "Anouk moves.", 16), fact(&first, "Sam rows.", 16), fact(&second, "Sam sails.", 16)];

    let pages = plan_pages(&facts, &HashMap::new(), &[slash.clone(), first.clone(), second.clone()]);

    let paths: Vec<&str> = pages.iter().map(|p| p.path.as_str()).collect();
    assert!(paths.contains(&"Relations/An ouk x.md"), "{paths:?}");
    assert!(
        paths.contains(&format!("Relations/Sam {}.md", &first.id.to_string()[..8]).as_str()),
        "{paths:?}"
    );
    assert!(
        paths.contains(&format!("Relations/Sam {}.md", &second.id.to_string()[..8]).as_str()),
        "{paths:?}"
    );
}

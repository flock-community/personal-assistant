use chrono::NaiveDate;
use pa_domain::tasks::{Fields, Replaced, TaskChange, Was, given_up, merge, moved};

#[test]
fn an_item_moves_up_down_and_to_either_end() {
    let order = ['a', 'b', 'c', 'd'];

    assert_eq!(moved(&order, 'c', 1), Some(vec!['a', 'c', 'b', 'd']));
    assert_eq!(moved(&order, 'b', 2), Some(vec!['a', 'c', 'b', 'd']));
    assert_eq!(moved(&order, 'd', 0), Some(vec!['d', 'a', 'b', 'c']));
    assert_eq!(moved(&order, 'a', 3), Some(vec!['b', 'c', 'd', 'a']));
    assert_eq!(moved(&order, 'b', 1), Some(order.to_vec()));
}

#[test]
fn a_position_past_the_end_moves_it_last_and_an_unknown_item_moves_nothing() {
    assert_eq!(moved(&['a', 'b', 'c'], 'a', 99), Some(vec!['b', 'c', 'a']));
    assert_eq!(moved(&['a', 'b'], 'z', 0), None);
}

fn fields(title: &str, description: &str, due: Option<NaiveDate>) -> Fields {
    Fields { title: title.into(), description: description.into(), due }
}

fn day(d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(2026, 12, d)
}

#[test]
fn a_field_changed_on_one_side_takes_that_sides_value() {
    let agreed = fields("a", "", None);

    let here = merge(&fields("b", "", None), &agreed, &agreed, false);
    let there = merge(&agreed, &agreed, &fields("c", "", None), false);

    assert_eq!((here.local.title.as_str(), here.replaced.is_empty()), ("b", true));
    assert_eq!((there.local.title.as_str(), there.replaced.is_empty()), ("c", true));
}

#[test]
fn a_field_changed_on_both_sides_takes_the_connectors_value_and_names_the_users_as_replaced() {
    let agreed = fields("a", "", None);

    let merged = merge(&fields("mine", "", None), &agreed, &fields("theirs", "", None), false);

    assert_eq!(merged.local.title, "theirs");
    assert_eq!(merged.replaced, Replaced { title: Some("mine".into()), ..Replaced::default() });
}

#[test]
fn both_sides_changing_a_field_to_the_same_value_replaces_nothing() {
    let agreed = fields("a", "", day(1));

    let merged = merge(&fields("same", "", day(2)), &agreed, &fields("same", "", day(2)), false);

    assert_eq!(merged.local, fields("same", "", day(2)));
    assert!(merged.replaced.is_empty());
}

#[test]
fn each_field_is_merged_alone() {
    let agreed = fields("a", "d", day(1));

    let merged = merge(&fields("mine", "d", day(1)), &agreed, &fields("a", "theirs", day(3)), false);

    assert_eq!(merged.local, fields("mine", "theirs", day(3)));
    assert!(merged.replaced.is_empty());
}

#[test]
fn the_due_day_of_a_task_that_repeats_always_takes_the_connectors_value() {
    let agreed = fields("a", "", day(1));

    let changed_here = merge(&fields("a", "", day(5)), &agreed, &agreed, true);
    let untouched = merge(&agreed, &agreed, &fields("a", "", day(2)), true);

    assert_eq!(changed_here.local.due, day(1));
    assert_eq!(changed_here.replaced.due, Some(day(5)));
    assert_eq!((untouched.local.due, untouched.replaced.is_empty()), (day(2), true));
}

#[test]
fn clearing_a_due_day_is_a_change() {
    let agreed = fields("a", "", day(1));
    let cleared = fields("a", "", None);

    assert_eq!(merge(&cleared, &agreed, &agreed, false).local.due, None);
    let both = merge(&cleared, &agreed, &fields("a", "", day(4)), false);
    assert_eq!((both.local.due, both.replaced.due), (day(4), Some(None)));
    assert_eq!(TaskChange::between(&agreed, &cleared, true).due, Some(Was { was: day(1), now: None }));
}

#[test]
fn only_the_fields_that_differ_from_the_agreed_values_are_in_a_change_and_the_due_day_only_when_allowed() {
    let agreed = fields("a", "d", day(1));
    let local = fields("b", "d", day(2));

    let change = TaskChange::between(&agreed, &local, false);

    assert_eq!(change.title, Some(Was { was: "a".into(), now: "b".into() }));
    assert_eq!((change.description, change.due), (None, None));
    assert!(TaskChange::between(&agreed, &agreed, true).is_empty());
}

#[test]
fn a_given_up_change_takes_the_connectors_values_and_names_only_the_values_the_user_changed() {
    let agreed = fields("a", "d", day(1));

    let merged = given_up(&fields("mine", "d", day(5)), &agreed, &fields("a", "theirs", day(1)));

    assert_eq!(merged.local, fields("a", "theirs", day(1)));
    assert_eq!(
        merged.replaced,
        Replaced { title: Some("mine".into()), description: None, due: Some(day(5)) }
    );
}

#[test]
fn a_value_at_the_connector_that_the_last_send_carried_is_taken_as_agreed() {
    let agreed = fields("a", "d", None);
    let tried = Replaced { title: Some("b".into()), due: Some(day(2)), ..Replaced::default() };

    let settled = agreed.settled_by(&tried, &fields("b", "other", day(3)));

    assert_eq!(settled, fields("b", "d", None), "the title matches the send; the due day does not");
}

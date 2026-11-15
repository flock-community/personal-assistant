use pa_domain::tasks::moved;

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

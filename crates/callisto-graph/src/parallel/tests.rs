use super::map_in_parallel;

#[test]
fn results_keep_the_order_of_the_items() {
    let items: Vec<usize> = (0..1000).collect();
    assert_eq!(
        map_in_parallel(&items, |item| item * 2),
        items.iter().map(|item| item * 2).collect::<Vec<_>>()
    );
}

#[test]
fn a_short_list_and_an_empty_one_are_mapped_too() {
    assert_eq!(map_in_parallel(&[1, 2, 3], |item| item + 1), vec![2, 3, 4]);
    assert!(map_in_parallel(&[] as &[u8], |item| *item).is_empty());
}

#[test]
fn a_panic_in_the_work_is_raised_again() {
    let items: Vec<usize> = (0..1000).collect();
    let outcome = std::panic::catch_unwind(|| map_in_parallel(&items, |item| assert_ne!(*item, 700)));
    assert!(outcome.is_err());
}

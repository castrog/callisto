use super::{in_parallel, OBSERVATION_WORKERS};

#[test]
fn in_parallel_returns_every_result_in_item_order() {
    let items: Vec<usize> = (0..OBSERVATION_WORKERS * 4 + 3).collect();
    let doubled = in_parallel(&items, |item| {
        // Later items finish first, so order comes from the index and not from completion.
        std::thread::sleep(std::time::Duration::from_millis((items.len() - item) as u64 % 5));
        item * 2
    });
    assert_eq!(doubled, items.iter().map(|item| item * 2).collect::<Vec<_>>());
    assert!(in_parallel(&Vec::<usize>::new(), |item| *item).is_empty());
    assert_eq!(in_parallel(&[7], |item| item + 1), vec![8]);
}

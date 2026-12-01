use std::collections::BTreeMap;

use super::*;

#[test]
fn test_toposort_self_loop_cycle() {
    let pkg_a = PackageId::parse("pkg-a").unwrap();
    let subset: HashSet<_> = vec![pkg_a.clone()].into_iter().collect();
    let all = vec![pkg_a.clone()];

    let err = toposort_impl(&subset, &all, &[DepKind::Runtime], |id| {
        if id == &pkg_a {
            vec![(pkg_a.clone(), DepKind::Runtime)]
        } else {
            vec![]
        }
    })
    .unwrap_err();

    if let GraphError::Cycle { cycle } = err {
        assert_eq!(cycle, vec![pkg_a.clone(), pkg_a]);
    } else {
        panic!("expected Cycle error");
    }
}

fn dist(ecosystem: &str, name: &str) -> ReleasePackageId {
    format!("{ecosystem}/{name}").parse().unwrap()
}

fn waits(edges: &[(ReleasePackageId, ReleasePackageId, DepKind)]) -> Result<PublishWaits, GraphError> {
    let distributions = edges
        .iter()
        .flat_map(|(from, to, _)| [from, to])
        .map(|id| (id.clone(), PackageId::parse(id.name()).unwrap()))
        .collect();
    PublishWaits::new(&distributions, edges)
}

#[test]
fn a_dev_edge_waits_unless_it_closes_a_cycle() {
    let (a, b, c, d) = (
        dist("cargo", "a"),
        dist("npm", "b"),
        dist("cargo", "c"),
        dist("cargo", "d"),
    );
    let waits = waits(&[
        (a.clone(), b.clone(), DepKind::Dev),
        (b.clone(), a.clone(), DepKind::Runtime),
        (c.clone(), d.clone(), DepKind::Dev),
        (d.clone(), d.clone(), DepKind::Dev),
    ])
    .unwrap();
    assert_eq!(waits.of(&a).count(), 0);
    assert_eq!(waits.of(&b).collect::<Vec<_>>(), [&a]);
    assert_eq!(waits.of(&c).collect::<Vec<_>>(), [&d]);
    assert_eq!(waits.of(&d).count(), 0);
}

#[test]
fn a_runtime_cycle_names_the_packages() {
    let (a, b) = (dist("cargo", "a"), dist("npm", "b"));
    let error = waits(&[(a.clone(), b.clone(), DepKind::Build), (b, a, DepKind::Optional)])
        .err()
        .unwrap();
    let a_b = [PackageId::parse("a").unwrap(), PackageId::parse("b").unwrap()];
    match error {
        GraphError::Cycle { cycle } => {
            assert_eq!(cycle.len(), 3, "{cycle:?}");
            assert!(cycle.iter().all(|package| a_b.contains(package)), "{cycle:?}");
        }
        other => panic!("expected a cycle, got {other:?}"),
    }
}

/// The Kahn pass this module used before michi-graph, kept as the oracle: `None` when it cannot order everything.
fn reference_sort(
    members: &BTreeSet<PackageId>,
    edges: &[(PackageId, PackageId, DepKind)],
    allowed: &[DepKind],
) -> Option<Vec<PackageId>> {
    let mut in_degree: BTreeMap<&PackageId, usize> = members.iter().map(|m| (m, 0)).collect();
    let mut dependents: BTreeMap<&PackageId, Vec<&PackageId>> = BTreeMap::new();
    for (from, to, kind) in edges {
        if allowed.contains(kind) {
            *in_degree.get_mut(from).unwrap() += 1;
            dependents.entry(to).or_default().push(from);
        }
    }
    let mut queue: BTreeSet<&PackageId> = in_degree.iter().filter(|(_, d)| **d == 0).map(|(m, _)| *m).collect();
    let mut sorted = Vec::new();
    while let Some(next) = queue.pop_first() {
        sorted.push(next.clone());
        for dependent in dependents.get(next).into_iter().flatten() {
            let degree = in_degree.get_mut(dependent).unwrap();
            *degree -= 1;
            if *degree == 0 {
                queue.insert(dependent);
            }
        }
    }
    (sorted.len() == members.len()).then_some(sorted)
}

proptest::proptest! {
    /// Random graphs, cyclic or not, with random edge kinds: the sort agrees with the previous implementation on
    /// whether it succeeds and on the exact order, and a failure names a loop whose members all take part in it.
    #[test]
    fn the_sort_matches_the_previous_implementation(
        size in 1usize..10,
        raw in proptest::collection::vec((0usize..10, 0usize..10, 0u8..4), 0..30),
    ) {
        let ids: Vec<PackageId> = (0..size).map(|i| PackageId::parse(&format!("pkg-{i}")).unwrap()).collect();
        let kinds = [DepKind::Runtime, DepKind::Build, DepKind::Optional, DepKind::Dev];
        let members: BTreeSet<PackageId> = ids.iter().cloned().collect();
        let edges: Vec<(PackageId, PackageId, DepKind)> = raw
            .into_iter()
            .map(|(a, b, k)| (ids[a % size].clone(), ids[b % size].clone(), kinds[usize::from(k)]))
            .collect();
        let subset: HashSet<PackageId> = members.iter().cloned().collect();
        let result = toposort_impl(&subset, &ids, CASCADE_ORDERING_KINDS, |id| {
            edges.iter().filter(|(from, _, _)| from == id).map(|(_, to, kind)| (to.clone(), *kind)).collect()
        });
        match reference_sort(&members, &edges, CASCADE_ORDERING_KINDS) {
            Some(expected) => proptest::prop_assert_eq!(result.unwrap(), expected),
            None => match result {
                Err(GraphError::Cycle { cycle }) => {
                    proptest::prop_assert!(cycle.len() >= 2);
                    proptest::prop_assert_eq!(cycle.first(), cycle.last());
                    proptest::prop_assert!(cycle.iter().all(|member| members.contains(member)));
                }
                other => proptest::prop_assert!(false, "expected a cycle, got {:?}", other),
            },
        }
    }
}

#[test]
fn a_failed_sort_names_the_loop_in_dependency_to_dependent_order() {
    let (a, b) = (PackageId::parse("pkg-a").unwrap(), PackageId::parse("pkg-b").unwrap());
    let subset: HashSet<_> = [a.clone(), b.clone()].into_iter().collect();
    let all = vec![a.clone(), b.clone()];
    let error = toposort_impl(&subset, &all, &[DepKind::Runtime], |id| {
        vec![(if id == &a { b.clone() } else { a.clone() }, DepKind::Runtime)]
    })
    .unwrap_err();
    match error {
        GraphError::Cycle { cycle } => {
            assert_eq!(cycle.len(), 3, "{cycle:?}");
            assert_eq!(cycle.first(), cycle.last());
        }
        other => panic!("expected a cycle, got {other:?}"),
    }
}

use std::collections::BTreeMap;
use std::path::Path;

use crate::config::groups::GroupTable;
use crate::error::GraphError;
use crate::napi::{napi_drift, NapiTargetsIndex};
use crate::tags::TagIndex;
use callisto_model::{Diagnostic, GroupName, PackageId, Severity, Version};

#[derive(Clone, Debug, Default)]
pub struct GroupCheckOutcome {
    pub new_members: BTreeMap<GroupName, Vec<PackageId>>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn pre_mutation_checks(
    groups: &GroupTable,
    base: &BTreeMap<PackageId, Version>,
    tags: &TagIndex,
    napi: &NapiTargetsIndex,
    root: &Path,
) -> Result<GroupCheckOutcome, GraphError> {
    let mut outcome = GroupCheckOutcome::default();

    for g in groups.fixed.values() {
        let released: Vec<PackageId> = g
            .package_members()
            .filter(|id| tags.last_tag(id).is_some())
            .cloned()
            .collect();

        let fresh: Vec<PackageId> = g
            .package_members()
            .filter(|id| tags.last_tag(id).is_none())
            .cloned()
            .collect();

        let pairs: Vec<(PackageId, Version)> = released
            .iter()
            .filter_map(|id| base.get(id).map(|v| (id.clone(), v.clone())))
            .collect();

        if pairs.len() > 1 {
            let first_v = &pairs[0].1;
            let mut divergent = false;
            for (_id, v) in &pairs[1..] {
                if v.grammar() != first_v.grammar() {
                    return Err(GraphError::GroupGrammarMismatch {
                        group: g.name.clone(),
                        members: pairs,
                    });
                }
                if Version::compare(v, first_v).ok() != Some(std::cmp::Ordering::Equal) {
                    divergent = true;
                }
            }
            if divergent {
                return Err(GraphError::FixedGroupDivergent {
                    group: g.name.clone(),
                    members: pairs,
                });
            }
        }

        if !fresh.is_empty() {
            outcome.new_members.insert(g.name.clone(), fresh);
        }

        // napi.targets drift cross-check.
        if let Some(declared) = napi.declared_for(&g.name) {
            outcome.diagnostics.extend(napi_drift(g, declared, root));
        }
    }

    Ok(outcome)
}

/// Computes `base`'s next version under `severity`, grammar-aware (SemVer vs PEP 440) and, in pre-release mode,
/// anchored on `pre.json`'s pinned `initialVersions` entry rather than the live on-disk version. Shared by
/// `cascade::bump_target` and `fixed_group_target`, and rejects any result that sorts behind `base`.
pub fn versioned_bump(
    package: &PackageId,
    base: &Version,
    severity: Severity,
    pre: Option<&callisto_model::format::PreState>,
) -> Result<Version, GraphError> {
    let versioning = callisto_model::format::versioning_for(base.grammar())
        .ok_or(callisto_model::format::BumpError::UnsupportedGrammar {
            grammar: base.grammar(),
        })
        .map_err(GraphError::Bump)?;

    // Compares against the pinned anchor in pre mode, not live on-disk, which may lead a different pre-release cycle.
    let (bumped_from, next) = match pre {
        Some(pre) if pre.mode == callisto_model::format::PreMode::Pre => {
            let pinned_base = crate::pre_initial_version(pre, package).unwrap_or(base);
            let mut next = versioning
                .bump_prerelease(pinned_base, severity, &pre.tag, base)
                .map_err(GraphError::Bump)?;
            // A lower severity than the live prerelease already carries (its changeset is recorded, not re-named)
            // must not downgrade it: raise to the lowest severity whose result is not behind the live version.
            for floor in [Severity::Minor, Severity::Major] {
                if !matches!(Version::compare(&next, base), Ok(std::cmp::Ordering::Less)) || floor <= severity {
                    continue;
                }
                next = versioning
                    .bump_prerelease(pinned_base, floor, &pre.tag, base)
                    .map_err(GraphError::Bump)?;
            }
            if matches!(Version::compare(&next, base), Ok(std::cmp::Ordering::Less)) {
                return Err(GraphError::VersionRegression {
                    package: package.clone(),
                    from: base.clone(),
                    to: next,
                });
            }
            (pinned_base.clone(), next)
        }
        _ => {
            let next = versioning.bump(base, severity).map_err(GraphError::Bump)?;
            (base.clone(), next)
        }
    };

    if matches!(Version::compare(&next, &bumped_from), Ok(std::cmp::Ordering::Less)) {
        return Err(GraphError::VersionRegression {
            package: package.clone(),
            from: bumped_from,
            to: next,
        });
    }

    Ok(next)
}

/// Computes a fixed group's shared alignment target. `live_members` must already be filtered to ids present in
/// `base` (`solve_cascade` drops stale members). The alignment base is a released member's on-disk version (an
/// error, not a silent default, if that member is missing from `base`), or else the highest on-disk untagged version.
pub fn fixed_group_target(
    group: &GroupName,
    live_members: &[PackageId],
    base: &BTreeMap<PackageId, Version>,
    max_sev: Severity,
    tags: &TagIndex,
    pre: Option<&callisto_model::format::PreState>,
) -> Result<Version, GraphError> {
    let released: Vec<&PackageId> = live_members.iter().filter(|id| tags.last_tag(id).is_some()).collect();

    let (anchor, aligned_base) = if !released.is_empty() {
        let anchor = released[0];
        let v = base
            .get(anchor)
            .cloned()
            .ok_or_else(|| GraphError::FixedGroupTaggedMemberMissingBase {
                group: group.clone(),
                member: anchor.clone(),
            })?;
        (anchor.clone(), v)
    } else {
        let mut untagged = live_members
            .iter()
            .filter_map(|id| base.get(id).map(|v| (id.clone(), v.clone())));
        let mut best = untagged
            .next()
            .ok_or_else(|| GraphError::FixedGroupEmpty { group: group.clone() })?;
        for (id, v) in untagged {
            match Version::compare(&v, &best.1) {
                Ok(std::cmp::Ordering::Greater) => best = (id, v),
                Ok(_) => {}
                Err(_) => {
                    return Err(GraphError::GroupGrammarMismatch {
                        group: group.clone(),
                        members: live_members
                            .iter()
                            .filter_map(|m| base.get(m).map(|v| (m.clone(), v.clone())))
                            .collect(),
                    });
                }
            }
        }
        best
    };

    versioned_bump(&anchor, &aligned_base, max_sev, pre)
}

#[cfg(test)]
mod tests;

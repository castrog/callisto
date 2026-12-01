use super::*;

#[test]
fn dry_run_yields_no_permit() {
    assert!(ApplyPermit::granted_unless_dry_run(true).is_none());
}

#[test]
fn real_run_yields_a_permit() {
    assert!(ApplyPermit::granted_unless_dry_run(false).is_some());
}

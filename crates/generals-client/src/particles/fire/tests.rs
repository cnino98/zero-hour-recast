use super::*;

use crate::particles::tests::template;

#[test]
fn required_fire_templates_resolve_in_authored_order_and_missing_names_fail() {
    let pending = Pending {
        projectiles: BTreeMap::new(),
        module_names: vec!["Storm".into()],
        bindings: BTreeMap::from([(
            4,
            (vec!["Flame".into(), "Ring".into()], vec!["Storm".into()]),
        )]),
    };
    let templates = [template("Ring"), template("Storm"), template("Flame")];
    let resolved = pending.resolve(&templates).unwrap();
    assert_eq!(resolved.bindings[&4].draw, [2, 0]);
    assert_eq!(resolved.module_templates["Storm"], 1);
    let missing = Pending {
        projectiles: BTreeMap::new(),
        module_names: Vec::new(),
        bindings: BTreeMap::from([(4, (vec!["Absent".into()], Vec::new()))]),
    };
    assert!(missing.resolve(&templates).is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/particles/fire/tests/installed_tests.rs"
));

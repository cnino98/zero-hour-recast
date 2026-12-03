use super::*;
use generals_assets::{content, virtual_assets::Asset};

#[test]
fn first_interface_data_is_not_overwritten_or_merged_with_later_modules() {
    let file = content::scan(Asset {
        path: "production.ini".into(), origin: "independent ProductionUpdate data".into(),
        bytes: b"Object Factory\nBehavior=ProductionUpdate First\nMaxQueueEntries=3\nQuantityModifier=FirstUnit 2\nDisabledTypesToProcess=DISABLED_HELD\nNumDoorAnimations=1\nDoorOpeningTime=100\nEnd\nBehavior=ProductionUpdate Second\nMaxQueueEntries=7\nQuantityModifier=SecondUnit 4\nDisabledTypesToProcess=NONE\nNumDoorAnimations=2\nDoorOpeningTime=200\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let object = &file.declarations[0];
    assert_eq!(queue_limit(object).unwrap(), 3);
    assert_eq!(
        quantities(object).unwrap().unwrap(),
        [("FirstUnit".into(), 2)]
    );
    assert_eq!(disabled_types(object).unwrap(), 1 << 3);
    assert_eq!(doors(object).unwrap().opening, 3);
    let later = additional(object).unwrap();
    assert_eq!(later.len(), 1);
    assert_eq!(later[0].queue_limit, 7);
    assert_eq!(later[0].quantities, [("SecondUnit".into(), 4)]);
    assert_eq!(later[0].disabled_types, 0);
    assert_eq!(later[0].doors.count, 2);
    assert_eq!(later[0].doors.opening, 6);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/production/instance_tests/installed_tests.rs"
));

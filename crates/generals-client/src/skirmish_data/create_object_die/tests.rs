use super::*;
use generals_assets::content;
use generals_assets::virtual_assets::Asset;

#[test]
fn native_nullable_lists_and_health_transfer_flag_are_explicit() {
    let parse = |fields: &str| {
        let file = content::scan(Asset {
            path: "native.ini".into(),
            origin: "CreateObjectDie field table".into(),
            bytes: format!("Object Source\nBehavior=CreateObjectDie Once\n{fields}\nEnd\nEnd\n")
                .into_bytes(),
        })
        .unwrap();
        load(std::slice::from_ref(&file), &file.declarations[0])
    };
    assert!(parse("").unwrap()[0].actions.is_empty());
    assert!(parse("CreationList=NONE").unwrap()[0].actions.is_empty());
    assert!(!parse("").unwrap()[0].transfer_previous_health);
    assert!(parse("TransferPreviousHealth=Yes").unwrap()[0].transfer_previous_health);
    assert!(!parse("TransferPreviousHealth=No").unwrap()[0].transfer_previous_health);
    assert!(parse("TransferPreviousHealth=Maybe").is_err());
    assert!(parse("TransferSelection=Yes").is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/create_object_die/tests/installed_tests.rs"
));

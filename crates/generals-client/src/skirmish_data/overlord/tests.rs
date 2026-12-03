use super::*;
use generals_assets::{content, virtual_assets::Asset};

fn fixture(creation: &str, command: &str, list: &str) -> Vec<ContentFile> {
    vec![
        content::scan(Asset {
            path: "attachment.ini".into(),
            origin: "attachment admission regression".into(),
            bytes: format!(
                "Object RenamedCarrier\n Behavior = HelixContain Container\n End\n \
             Behavior = ObjectCreationUpgrade Attachment\n \
             TriggeredBy = Upgrade_Infa_ChinaHelixBattleBunker\n {creation}\n End\n \
             {command}\nEnd\n{list}\n"
            )
            .into_bytes(),
        })
        .unwrap(),
    ]
}

#[test]
fn attachment_without_command_change_or_conflicts_keeps_source_absence() {
    let files = fixture(
        "UpgradeObject = BunkerCreation",
        "",
        "ObjectCreationList BunkerCreation\n CreateObject\n \
         ObjectNames = PortableBunker\n Count = 1\n ContainInsideSourceObject = Yes\n End\nEnd",
    );
    let object = definition(&files, "Object", "RenamedCarrier").unwrap();
    let rules = upgrades(&files, object).unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].object, "PortableBunker");
    assert_eq!(rules[0].trigger, "Upgrade_Infa_ChinaHelixBattleBunker");
    assert!(rules[0].command_set.is_none());
    assert!(rules[0].conflicts.is_empty());
}

#[test]
fn attachment_rejects_missing_ocl_and_nonunique_or_uncontained_child() {
    for list in [
        String::new(),
        "ObjectCreationList BunkerCreation\n CreateObject\n ObjectNames = First Second\n \
         Count = 1\n ContainInsideSourceObject = Yes\n End\nEnd"
            .into(),
        "ObjectCreationList BunkerCreation\n CreateObject\n ObjectNames = First\n \
         Count = 2\n ContainInsideSourceObject = Yes\n End\nEnd"
            .into(),
        "ObjectCreationList BunkerCreation\n CreateObject\n ObjectNames = First\n \
         Count = 1\n ContainInsideSourceObject = No\n End\nEnd"
            .into(),
    ] {
        let files = fixture("UpgradeObject = BunkerCreation", "", &list);
        let object = definition(&files, "Object", "RenamedCarrier").unwrap();
        assert!(upgrades(&files, object).is_err(), "{list}");
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/overlord/tests/installed_tests.rs"
));

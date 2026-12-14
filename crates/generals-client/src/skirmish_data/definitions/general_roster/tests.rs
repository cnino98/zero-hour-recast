use super::*;
use generals_assets::virtual_assets::Asset;

fn fixture(text: &str) -> Vec<ContentFile> {
    vec![
        content::scan(Asset {
            path: "roster.ini".into(),
            origin: "native roster contracts".into(),
            bytes: text.as_bytes().to_vec(),
        })
        .unwrap(),
    ]
}

#[test]
fn command_roster_uses_final_slots_both_upgrade_branches_and_authored_spawns() {
    let files = fixture(concat!(
        "Object Producer\nCommandSet=Base\n",
        "Behavior=CommandSetUpgrade Upgrade\nCommandSet=Normal\nCommandSetAlt=Alternate\nEnd\n",
        "Behavior=SpawnBehavior Spawn\nSpawnTemplateName=SlaveA SlaveB\nEnd\n",
        "Behavior=SpawnBehavior FreeCollector\nSpawnTemplateName=Collector\nEnd\nEnd\n",
        "CommandSet Base\n1=Old\n1=Build\n2=Research\nEnd\n",
        "CommandSet Normal\n1=UpgradeBuild\nEnd\n",
        "CommandSet Alternate\n1=AltBuild\nEnd\n",
        "CommandButton Old\nCommand=UNIT_BUILD\nObject=Replaced\nEnd\n",
        "CommandButton Build\nCommand=DOZER_CONSTRUCT\nObject=Building\nEnd\n",
        "CommandButton Research\nCommand=PLAYER_UPGRADE\nObject=NotProduction\nEnd\n",
        "CommandButton UpgradeBuild\nCommand=UNIT_BUILD\nObject=UpgradedUnit\nEnd\n",
        "CommandButton AltBuild\nCommand=UNIT_BUILD\nObject=AlternateUnit\nEnd\n",
    ));
    let commands = super::super::super::production::command_sets(&files).unwrap();
    let objects = children(
        &files,
        &commands,
        definition(&files, "Object", "Producer").unwrap(),
    )
    .unwrap();
    assert_eq!(
        objects,
        [
            "Building",
            "UpgradedUnit",
            "AlternateUnit",
            "SlaveA",
            "SlaveB",
            "Collector"
        ]
    );
}

#[test]
fn intrinsic_flags_preserve_specific_building_worker_and_chinook_categories() {
    let cases = [
        ("STRUCTURE COMMANDCENTER FS_FACTORY", Kind::CommandCenter),
        ("INFANTRY DOZER HARVESTER", Kind::Builder),
        ("STRUCTURE FS_SUPPLY_CENTER FS_POWER", Kind::SupplyCenter),
        ("STRUCTURE FS_BARRACKS FS_FACTORY", Kind::Barracks),
        ("STRUCTURE FS_FACTORY", Kind::Factory),
        ("STRUCTURE FS_POWER", Kind::PowerPlant),
        ("STRUCTURE DEMOTRAP", Kind::Defense),
        ("STRUCTURE REBUILD_HOLE", Kind::TechBuilding),
        ("VEHICLE AIRCRAFT HARVESTER CAN_ATTACK", Kind::Harvester),
        ("AIRCRAFT CAN_ATTACK", Kind::Vehicle),
        ("PORTABLE_STRUCTURE CAN_ATTACK", Kind::Vehicle),
        ("PROJECTILE VEHICLE", Kind::Effect),
        ("PROJECTILE AIRCRAFT", Kind::Effect),
    ];
    for (flags, expected) in cases {
        let files = fixture(&format!("Object ArbitraryName\nKindOf={flags}\nEnd\n"));
        let actual = object_kind(&files, &files[0].declarations[0]).unwrap();
        assert!(actual == expected, "wrong category for {flags}");
    }
    let files = fixture(
        "Object ArbitraryName\nKindOf=VEHICLE\nLocomotor=SET_NORMAL Tracked\nEnd\nLocomotor Tracked\nAppearance=TREADS\nEnd\n",
    );
    assert!(object_kind(&files, &files[0].declarations[0]).unwrap() == Kind::Tank);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/general_roster/tests/installed_tests.rs"
));

#[test]
fn stationary_vehicle_none_locomotor_is_not_a_template_name() {
    let files = fixture("Object ShellVehicle\nKindOf=VEHICLE\nLocomotor=SET_NORMAL None\nEnd\n");
    let kind = object_kind(&files, &files[0].declarations[0]).unwrap();
    assert!(matches!(kind, Kind::Vehicle));
}

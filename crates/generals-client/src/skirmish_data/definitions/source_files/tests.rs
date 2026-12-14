use super::*;

#[test]
fn upgrade_redefinitions_preserve_identity_and_overlay_only_declared_fields() {
    let file = |source: &str| {
        content::scan(generals_assets::virtual_assets::Asset {
            path: "upgrade.ini".into(),
            origin: "UpgradeCenter sequential field assignment".into(),
            bytes: source.as_bytes().to_vec(),
        })
        .unwrap()
    };
    let mut files = [
        file(concat!(
            "Upgrade First\nType=OBJECT\nBuildTime=5\nBuildCost=500\nBuildCost=600\nButtonImage=Original\nEnd\n",
            "Upgrade Second\nBuildCost=100\nEnd\n",
            "Upgrade First\nBuildCost=700\nEnd\n",
            "Object Duplicate\nEnd\nObject Duplicate\nEnd\n",
        )),
        file("Upgrade First\nBuildTime=7\nResearchSound=LaterSound\nEnd\n"),
    ];
    reconcile_upgrades(&mut files).unwrap();
    let upgrades: Vec<_> = files
        .iter()
        .flat_map(|file| &file.declarations)
        .filter(|item| item.kind == "Upgrade")
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(upgrades, ["First", "Second"]);
    let first = super::super::super::definition(&files, "Upgrade", "First").unwrap();
    for (key, expected) in [
        ("Type", "OBJECT"),
        ("BuildTime", "7"),
        ("BuildCost", "700"),
        ("ButtonImage", "Original"),
        ("ResearchSound", "LaterSound"),
    ] {
        assert_eq!(
            super::super::super::text(&first.lines, 0, key).unwrap(),
            expected
        );
    }
    let second = super::super::super::definition(&files, "Upgrade", "Second").unwrap();
    assert_eq!(
        super::super::super::text(&second.lines, 0, "BuildCost").unwrap(),
        "100"
    );
    assert!(super::super::super::definition(&files, "Object", "Duplicate").is_err());
}

#[test]
fn general_sources_load_only_selected_families_and_preserve_base_reskins() {
    let directory = std::env::temp_dir()
        .join("generals-client-tests")
        .join(format!("general-source-fixture-{}", std::process::id()));
    for name in SOURCE_NAMES {
        let path = directory.join(format!("data/ini/{name}.ini"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }
    std::fs::write(
        directory.join("data/ini/default/object.ini"),
        b"Object DefaultThingTemplate\nEnd\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("data/ini/object/americaair.ini"),
        b"Object AmericaJetRaptor\nBuildCost=1400\nKindOf=VEHICLE\nEnd\n",
    )
    .unwrap();
    let assets = VirtualAssets::from_layers(vec![generals_assets::virtual_assets::Layer::Loose(
        directory.clone(),
    )]);
    // No General files exist yet: an ordinary match must not read them.
    effective(&assets, &["AmericaJetRaptor"]).unwrap();
    std::fs::write(
        directory.join("data/ini/object/airforcegeneral.ini"),
        b"ObjectReskin AirF_AmericaJetRaptor AmericaJetRaptor\nGeometryMajorRadius=14\nEnd\nObject AFG_AmericaVehicleChinook\nBuildCost=950\nEnd\n",
    )
    .unwrap();
    let (files, metadata) = effective(
        &assets,
        &["AirF_AmericaJetRaptor", "AFG_AmericaVehicleChinook"],
    )
    .unwrap();
    for (name, cost) in [
        ("AmericaJetRaptor", 1400),
        ("AirF_AmericaJetRaptor", 1400),
        ("AFG_AmericaVehicleChinook", 950),
    ] {
        let object = super::super::super::definition(&files, "Object", name).unwrap();
        assert_eq!(
            super::super::super::unsigned(&object.lines, 0, "BuildCost").unwrap(),
            cost
        );
    }
    assert!(
        metadata["AirF_AmericaJetRaptor"]
            .kind_of
            .contains("VEHICLE")
    );
    let reskin =
        super::super::super::definition(&files, "Object", "AirF_AmericaJetRaptor").unwrap();
    assert_eq!(
        super::super::super::unsigned(&reskin.lines, 0, "GeometryMajorRadius").unwrap(),
        14
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn flammable_tree_closure_includes_ember_objects_from_fire_spread() {
    let file = content::scan(generals_assets::virtual_assets::Asset {
        path: "trees.ini".into(),
        origin: "FireSpreadUpdate OCLEmbers dependency".into(),
        bytes: b"Object GenericTree\nBehavior = FireSpreadUpdate Fire\nOCLEmbers = Burning\nEnd\nEnd\nObject BurningEmber\nEnd\nObjectCreationList Burning\nCreateObject\nObjectNames = BurningEmber\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    assert_eq!(
        physical_ocl_dependencies(&[file], &["GenericTree"]).unwrap(),
        ["BurningEmber"]
    );
}

#[test]
fn actual_map_then_solo_loading_reconciles_inherited_modules_and_raw_ai_order() {
    use generals_assets::virtual_assets::Layer;
    let directory = write_map_override_fixture();
    let assets = VirtualAssets::from_layers(vec![Layer::Loose(directory.clone())]);
    let changes =
        crate::content::world_data::map_content(&assets, "maps/fixture/test.map").unwrap();
    assert_eq!(changes.raw_sources[0].bytes, MAP);
    assert_eq!(changes.raw_sources[1].bytes, SOLO);
    assert_eq!(changes.raw_sources[0].path, "maps/fixture/map.ini");
    assert_eq!(changes.raw_sources[1].path, "maps/fixture/solo.ini");
    let original_map = assets.read("maps/fixture/map.ini").unwrap();
    let original_solo = assets.read("maps/fixture/solo.ini").unwrap();
    assert_eq!(changes.raw_sources[0].origin, original_map.origin);
    assert_eq!(changes.raw_sources[1].origin, original_solo.origin);
    let assets = assets
        .with_map_ini_provenance(changes.effective_files, changes.raw_sources)
        .unwrap();
    let definitions = crate::content::world_data::object_definitions(&assets).unwrap();
    let object = &definitions["Tank"];
    let behaviors = crate::skirmish_data::blocks(&object.lines, 0, "Behavior").unwrap();
    let tags: Vec<_> = behaviors
        .iter()
        .map(|lines| lines[0].tokens[2].as_str())
        .collect();
    assert_eq!(tags, ["Physics", "SoloStealth", "SharedAI"]);
    assert_eq!(
        crate::skirmish_data::text(behaviors[1], 1, "StealthDelay").unwrap(),
        "99"
    );
    assert_eq!(
        crate::skirmish_data::text(behaviors[2], 1, "MoodAttackCheckRate").unwrap(),
        "100"
    );
    let (files, metadata) =
        crate::skirmish_data::source_files::effective(&assets, &["Tank"]).unwrap();
    let object = crate::skirmish_data::definition(&files, "Object", "Tank").unwrap();
    assert_eq!(
        crate::skirmish_data::blocks(&object.lines, 0, "Behavior")
            .unwrap()
            .len(),
        3
    );
    let modules = &metadata["Tank"].modules[0];
    assert!(metadata["Tank"].trainable);
    assert_eq!(
        metadata["Tank"]
            .kind_of
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["VEHICLE"]
    );
    assert_eq!(
        crate::skirmish_data::text(&object.lines, 0, "IsTrainable").unwrap(),
        "Yes"
    );
    assert_eq!(
        crate::skirmish_data::text(&object.lines, 0, "KindOf").unwrap(),
        "VEHICLE"
    );
    assert_eq!(
        modules
            .iter()
            .map(|entry| (
                entry.family.as_str(),
                entry.tag.as_str(),
                entry.copied_from_default
            ))
            .collect::<Vec<_>>(),
        [
            ("ActiveBody", "Body", true),
            ("PhysicsBehavior", "Physics", true),
            ("StealthUpdate", "SoloStealth", false),
            ("AIUpdateInterface", "SharedAI", false),
        ]
    );
    let raw_solo = content::scan(original_solo).unwrap();
    for entry in modules.iter().filter(|entry| !entry.copied_from_default) {
        let physical = raw_solo.declarations[0]
            .lines
            .iter()
            .find(|line| line.tokens.get(2) == Some(&entry.tag))
            .unwrap();
        assert_eq!(entry.source.line, physical.line);
        assert_eq!(entry.source.path, raw_solo.path);
        assert_eq!(entry.source.origin, raw_solo.origin);
    }

    std::fs::remove_dir_all(directory).unwrap();
}

const MAP: &[u8] = b"Object Tank\nRemoveModule=ModuleTag_DefaultAutoHealBehavior\nReplaceModule=DefaultStealth\nBehavior=StealthUpdate NewStealth\nStealthDelay=77\nEnd\nEnd\nAddModule\nBehavior=TransportAIUpdate SharedAI\nEnd\nEnd\nEnd\nObject Tank\nAddModule\nBehavior=WanderAIUpdate SharedAI\nMoodAttackCheckRate=67\nEnd\nEnd\nEnd\n";
const SOLO: &[u8] = b"Object Tank\nReplaceModule=NewStealth\nBehavior=StealthUpdate SoloStealth\nStealthDelay=99\nEnd\nEnd\nAddModule\nBehavior=AIUpdateInterface SharedAI\nMoodAttackCheckRate=100\nEnd\nEnd\nEnd\n";

fn write_map_override_fixture() -> std::path::PathBuf {
    let directory = std::env::temp_dir()
        .join("generals-client-tests")
        .join(format!("metadata-map-fixture-{}", std::process::id()));
    for name in crate::skirmish_data::source_files::SOURCE_NAMES {
        let path = directory.join(format!("data/ini/{name}.ini"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }
    std::fs::write(directory.join("data/ini/default/object.ini"), b"Object DefaultThingTemplate\nKindOf=NONE\nBody=InactiveBody ModuleTag_DefaultInactiveBody\nEnd\nInheritableModule\nBehavior=AutoHealBehavior ModuleTag_DefaultAutoHealBehavior\nHealingAmount=2\nEnd\nBehavior=StealthUpdate DefaultStealth\nEnd\nEnd\nEnd\n").unwrap();
    std::fs::write(directory.join("data/ini/object/americavehicle.ini"), b"Object Tank\nKindOf=VEHICLE\nIsTrainable=Yes\nBody=ActiveBody Body\nMaxHealth=100\nEnd\nBehavior=AIUpdateInterface OriginalAI\nEnd\nBehavior=PhysicsBehavior Physics\nMass=5\nEnd\nEnd\n").unwrap();
    std::fs::create_dir_all(directory.join("maps/fixture")).unwrap();
    std::fs::write(directory.join("maps/fixture/map.ini"), MAP).unwrap();
    std::fs::write(directory.join("maps/fixture/solo.ini"), SOLO).unwrap();
    directory
}

#[test]
fn runtime_feedback_variations_enter_the_actual_roster_dependency_closure() {
    use generals_sim::skirmish::{Faction, Kind};
    let directory = std::env::temp_dir()
        .join("generals-client-tests")
        .join(format!("assistance-closure-fixture-{}", std::process::id()));
    for name in SOURCE_NAMES {
        let path = directory.join(format!("data/ini/{name}.ini"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }
    std::fs::write(
        directory.join("data/ini/default/object.ini"),
        b"Object DefaultThingTemplate\nEnd\n",
    )
    .unwrap();
    std::fs::write(directory.join("data/ini/object/system.ini"), b"Object MapPatriot\nBehavior=AssistedTargetingUpdate Assist\nLaserToTarget=FeedbackChoice\nEnd\nEnd\nObject FeedbackChoice\nBuildVariations=FeedbackA FeedbackB\nEnd\nObject FeedbackA\nEnd\nObject FeedbackB\nEnd\n").unwrap();
    let assets = VirtualAssets::from_layers(vec![generals_assets::virtual_assets::Layer::Loose(
        directory.clone(),
    )]);
    let mut roster = vec![("MapPatriot".to_owned(), Faction::Usa, Kind::Defense)];
    let (_, metadata) = with_runtime_dependencies(&assets, &mut roster).unwrap();
    assert_eq!(
        roster
            .iter()
            .map(|(name, _, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["MapPatriot", "FeedbackChoice", "FeedbackA", "FeedbackB"]
    );
    assert!(metadata.contains_key("FeedbackA"));
    assert!(metadata.contains_key("FeedbackB"));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn general_namespace_preflight_follows_typed_selected_references_only() {
    let file = content::scan(generals_assets::virtual_assets::Asset {
        path: "references.ini".into(), origin: "source reference preflight".into(),
        bytes: b"Object Selected\nBehavior=SpectreGunshipDeploymentUpdate Deploy\nGunshipTemplateName=AirF_ActualGunship\nEnd\nWeaponSet\nConditions=NONE\nWeapon=PRIMARY ToxinWeapon\nEnd\nEnd\nObject Unselected\nBehavior=SpectreGunshipDeploymentUpdate Deploy\nGunshipTemplateName=Lazr_Unselected\nEnd\nEnd\nWeapon ToxinWeapon\nProjectileObject=GC_Chem_ActualProjectile\nLaserName=BaseLaser\nEnd\n".to_vec(),
    }).unwrap();
    let files = [file];
    assert_eq!(
        general_reference_sources(&files, &["Selected".into()]).unwrap(),
        ["AirF_ActualGunship", "GC_Chem_ActualProjectile"]
    );
    assert!(
        general_reference_sources(&files, &["BaseUnarmed".into()])
            .unwrap()
            .is_empty()
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/source_files/tests/installed_tests.rs"
));

#[test]
fn later_upgrade_field_cannot_shadow_a_body_on_the_same_source_line() {
    let scan = |path: &str, source: &str| {
        content::scan(generals_assets::virtual_assets::Asset {
            path: path.into(),
            origin: "fixture".into(),
            bytes: source.as_bytes().to_vec(),
        })
        .unwrap()
    };
    let original = concat!(
        "Upgrade Upgrade_Example\nBuildCost = 100\nEnd\n",
        "Object DefaultThingTemplate\nEnd\n",
        "Object Unit\nBody = InactiveBody BodyTag\nEnd\nEnd\n",
    );
    // A field merged into the first Upgrade retains the line number of its
    // own file. Both the BuildTime assignment and the Unit body are on line 7.
    let mut baseline = [
        scan("base.ini", original),
        scan(
            "later.ini",
            "\n\n\n\n\nUpgrade Upgrade_Example\nBuildTime = 7\nEnd\n",
        ),
    ];
    reconcile_upgrades(&mut baseline).unwrap();
    let mut files = [scan("base.ini", original)];
    let metadata = module_metadata::load(&baseline, &[], &["Unit"]).unwrap();
    module_metadata::reconcile(&mut files, &baseline, &[], &metadata).unwrap();
    let unit = super::super::super::definition(&files, "Object", "Unit").unwrap();
    let bodies = super::super::super::blocks(&unit.lines, 0, "Body").unwrap();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0][0].tokens, ["Body", "InactiveBody", "BodyTag"]);
    assert!(super::super::super::field(&unit.lines, 0, "BuildTime").is_none());
}

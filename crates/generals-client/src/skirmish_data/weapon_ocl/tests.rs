use super::*;
use generals_assets::content;
use generals_assets::virtual_assets::Asset;

use generals_sim::skirmish::physical_ocl;

fn source(text: &str) -> Vec<ContentFile> {
    vec![
        content::scan(Asset {
            path: "weapon-ocl.ini".into(),
            origin: "ordinary detonation OCL contract".into(),
            bytes: text.as_bytes().to_vec(),
        })
        .unwrap(),
    ]
}

#[test]
fn ordinary_detonation_keeps_nugget_order_offsets_and_dependency_identity() {
    let files = source(
        "Weapon Shot\nProjectileDetonationOCL = Impact\nEnd\nObjectCreationList Impact\nCreateObject\nObjectNames = First Second\nCount = 2\nOffset = X:7 Y:-3 Z:2\nDisposition = LIKE_EXISTING\nPutInContainer = Carrier\nEnd\nCreateObject\nObjectNames = Second\nCount = 1\nDisposition = ON_GROUND_ALIGNED\nEnd\nEnd\nObject First\nKindOf = IMMOBILE\nEnd\nObject Second\nEnd\nObject Carrier\nEnd\n",
    );
    let weapon = definition(&files, "Weapon", "Shot").unwrap();
    let list = ordinary_list(&files, weapon).unwrap().unwrap();
    assert_eq!(list.name, "Impact");
    assert_eq!(list.objects.len(), 2);
    assert_eq!(list.objects[0].names, ["First", "Second"]);
    assert_eq!(list.objects[0].count, 2);
    assert_eq!(
        list.objects[0].offset.map(f32::to_bits),
        [7.0_f32, -3.0, 2.0].map(f32::to_bits)
    );
    assert_eq!(list.objects[0].disposition, physical_ocl::LIKE_EXISTING);
    assert_eq!(list.objects[0].container, "Carrier");
    assert_eq!(list.objects[1].names, ["Second"]);
    assert_eq!(list.objects[1].count, 1);
    assert_eq!(list.objects[1].disposition, physical_ocl::ON_GROUND);
    assert_eq!(
        dependencies(&files, weapon).unwrap(),
        ["First", "Second", "Carrier"]
    );
}

#[test]
fn specialized_fire_and_hazard_lists_keep_their_existing_admission() {
    for (name, kind) in [("FireFieldSmall", "IMMOBILE"), ("Hazard", "CLEANUP_HAZARD")] {
        let files = source(&format!(
            "Weapon Shot\nProjectileDetonationOCL = Impact\nEnd\nObjectCreationList Impact\nCreateObject\nObjectNames = {name}\nDisposition = ON_GROUND_ALIGNED\nEnd\nEnd\nObject {name}\nKindOf = {kind}\nEnd\n"
        ));
        let weapon = definition(&files, "Weapon", "Shot").unwrap();
        assert!(ordinary_list(&files, weapon).unwrap().is_none());
        assert!(dependencies(&files, weapon).unwrap().is_empty());
    }
    let files = source(
        "Weapon Shot\nProjectileDetonationOCL = Impact\nEnd\nObjectCreationList Impact\nCreateDebris\nModelNames = Model\nEnd\nEnd\n",
    );
    let error = ordinary_list(&files, definition(&files, "Weapon", "Shot").unwrap())
        .err()
        .expect("ordinary path must not silently discard untranslated nuggets");
    assert!(error.to_string().contains("untranslated nugget"));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/weapon_ocl/tests/installed_tests.rs"
));

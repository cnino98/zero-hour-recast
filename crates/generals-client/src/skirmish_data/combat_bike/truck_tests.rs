use super::*;
use generals_assets::{content, virtual_assets::Asset};

#[test]
fn truck_motion_requires_actual_draw_physics_and_supported_suspension_not_template_name() {
    for (draw, physics, normal, appearance, suspension, bounce, expected) in [
        ("W3DTruckDraw", true, true, "FOUR_WHEELS", "Yes", 0, true),
        ("W3DTruckDraw", true, true, "MOTORCYCLE", "Yes", 0, true),
        ("W3DModelDraw", true, true, "FOUR_WHEELS", "Yes", 0, false),
        ("W3DTruckDraw", false, true, "FOUR_WHEELS", "Yes", 0, false),
        ("W3DTruckDraw", true, false, "FOUR_WHEELS", "Yes", 0, false),
        ("W3DTruckDraw", true, true, "HOVER", "Yes", 0, false),
        ("W3DTruckDraw", true, true, "TREADS", "Yes", 0, false),
        ("W3DTruckDraw", true, true, "FOUR_WHEELS", "No", 0, false),
        ("W3DTruckDraw", true, true, "FOUR_WHEELS", "Yes", 50, false),
    ] {
        let text = format!(
            "Object AuthoredAlias\nDraw={draw} DrawTag\nEnd\n{}{}End\nLocomotor SourceMotion\nAppearance={appearance}\nHasSuspension={suspension}\nBounceAmount={bounce}\nEnd\n",
            if physics {
                "Behavior=PhysicsBehavior Physics\nEnd\n"
            } else {
                ""
            },
            if normal {
                "Locomotor=SET_NORMAL SourceMotion\n"
            } else {
                ""
            }
        );
        let file = content::scan(Asset {
            path: "truck.ini".into(),
            origin: "test".into(),
            bytes: text.into_bytes(),
        })
        .unwrap();
        assert_eq!(
            truck_suspension(std::slice::from_ref(&file), &file.declarations[0]).unwrap(),
            expected
        );
    }
}

#[test]
fn truck_suspension_checks_actual_sluggish_variants_as_well_as_normal() {
    for (appearance, bounce, expected) in [
        ("FOUR_WHEELS", 0, true),
        ("HOVER", 0, false),
        ("FOUR_WHEELS", 50, false),
    ] {
        let text = format!(
            "Object AuthoredAlias\nDraw=W3DTruckDraw DrawTag\nEnd\nBehavior=PhysicsBehavior Physics\nEnd\nLocomotor=SET_NORMAL Normal\nLocomotor=SET_SLUGGISH Sluggish\nEnd\nLocomotor Normal\nAppearance=FOUR_WHEELS\nHasSuspension=Yes\nEnd\nLocomotor Sluggish\nAppearance={appearance}\nHasSuspension=Yes\nBounceAmount={bounce}\nEnd\n"
        );
        let file = content::scan(Asset {
            path: "truck.ini".into(),
            origin: "test".into(),
            bytes: text.into_bytes(),
        })
        .unwrap();
        assert_eq!(
            truck_suspension(std::slice::from_ref(&file), &file.declarations[0]).unwrap(),
            expected
        );
    }
}

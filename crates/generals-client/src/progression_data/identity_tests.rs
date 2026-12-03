#[cfg(local_validation)]
use super::multiplayer_colors;
use super::player_template;
#[cfg(local_validation)]
use generals_assets::virtual_assets::VirtualAssets;
use generals_assets::{content, virtual_assets::Asset};
use generals_sim::skirmish::Faction;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/progression_data/identity_tests/installed_items.rs"
));

#[test]
fn player_identity_side_is_not_base_side_and_native_template_defaults_are_explicit() {
    let file = content::scan(Asset {
        path: "playertemplate.ini".into(), origin: "source identity fields".into(),
        bytes: b"PlayerTemplate FactionAmerica\nSide=AmericaLaserGeneral\nBaseSide=USA\nPlayableSide=Yes\nPreferredColor=R:67 G:104 B:254\nEnd\nPlayerTemplate Empty\nEnd\n".to_vec(),
    }).unwrap();
    let parsed = player_template(&file.declarations[0].lines, Faction::Usa).unwrap();
    assert_eq!(parsed.side, "AmericaLaserGeneral");
    assert_eq!(parsed.preferred_color, 0xff43_68fe);
    assert!(parsed.playable_side);
    let parsed = player_template(&file.declarations[1].lines, Faction::Civilian).unwrap();
    assert!(parsed.side.is_empty());
    assert!(!parsed.playable_side);
    assert_eq!(parsed.preferred_color, 0xff00_0000);
}

#[test]
fn general_identity_is_distinct_from_its_base_family() {
    for (faction, base, template) in [
        (
            Faction::UsaAirForce,
            Faction::Usa,
            "FactionAmericaAirForceGeneral",
        ),
        (
            Faction::UsaLaser,
            Faction::Usa,
            "FactionAmericaLaserGeneral",
        ),
        (
            Faction::UsaSuperweapon,
            Faction::Usa,
            "FactionAmericaSuperWeaponGeneral",
        ),
        (
            Faction::ChinaTank,
            Faction::China,
            "FactionChinaTankGeneral",
        ),
        (
            Faction::ChinaInfantry,
            Faction::China,
            "FactionChinaInfantryGeneral",
        ),
        (
            Faction::ChinaNuke,
            Faction::China,
            "FactionChinaNukeGeneral",
        ),
        (Faction::GlaToxin, Faction::Gla, "FactionGLAToxinGeneral"),
        (
            Faction::GlaDemolition,
            Faction::Gla,
            "FactionGLADemolitionGeneral",
        ),
        (
            Faction::GlaStealth,
            Faction::Gla,
            "FactionGLAStealthGeneral",
        ),
    ] {
        assert!(faction != base);
        assert!(faction.base() == base);
        assert_eq!(faction.player_template(), template);
        assert_ne!(faction.player_template(), base.player_template());
    }
}

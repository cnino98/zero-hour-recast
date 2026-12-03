use super::*;
use generals_assets::virtual_assets::Asset;

fn source(text: &str) -> ContentFile {
    content::scan(Asset {
        path: "faction-identity.ini".into(),
        origin: "source faction identity regression".into(),
        bytes: text.as_bytes().to_vec(),
    })
    .unwrap()
}

#[test]
fn faction_labels_use_source_side_and_template_order_not_display_name_or_family() {
    let templates = source(
        "PlayerTemplate FactionCivilian\nSide=Civilian\nEnd\nPlayerTemplate FactionChinaNukeGeneral\nSide=ChinaNukeGeneral\nStartingBuilding=Nuke_ChinaCommandCenter\nDisplayName=WrongDisplayName\nEnd\nPlayerTemplate FactionAmerica\nSide=America\nStartingBuilding=AmericaCommandCenter\nPlayableSide=No\nEnd\n",
    );
    let challenge = source("ChallengeGenerals\nEnd\n");
    let labels = BTreeMap::from([
        ("side:chinanukegeneral".into(), "Exact Nuke Label".into()),
        ("side:america".into(), "Exact USA Label".into()),
    ]);
    let (result, random) = choices(&templates, &challenge, &labels).unwrap();
    assert_eq!(result.len(), 2);
    assert!(result[0].faction == Faction::ChinaNuke);
    assert_eq!(result[0].label, "Exact Nuke Label");
    assert!(result[1].faction == Faction::Usa);
    assert!(random == [Faction::ChinaNuke, Faction::Usa]);
}

#[test]
fn locked_general_does_not_consume_later_side_identity() {
    let templates = source(
        "PlayerTemplate FactionChinaNukeGeneral\nSide=China\nStartingBuilding=Nuke_ChinaCommandCenter\nEnd\nPlayerTemplate FactionChina\nSide=China\nStartingBuilding=ChinaCommandCenter\nEnd\nPlayerTemplate FactionChinaTankGeneral\nSide=China\nStartingBuilding=Tank_ChinaCommandCenter\nEnd\n",
    );
    let challenge = source(
        "ChallengeGenerals\nGeneralPersona9\nPlayerTemplate=factionchinanukegeneral\nStartsEnabled=No\nEnd\nEnd\n",
    );
    let labels = BTreeMap::from([("side:china".into(), "Source China".into())]);
    let (result, random) = choices(&templates, &challenge, &labels).unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0].faction == Faction::China);
    assert!(random == [Faction::China, Faction::ChinaTank]);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/control_bar/factions/tests/installed_items.rs"
));

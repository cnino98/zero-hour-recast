use super::*;
use generals_assets::{content, virtual_assets::Asset};

fn fixture(body: &str) -> ContentFile {
    content::scan(Asset {
        path: "general-research.ini".into(),
        origin: "source research admission fixture".into(),
        bytes: body.as_bytes().to_vec(),
    })
    .unwrap()
}

#[test]
fn general_research_keeps_original_price_time_scope_and_command_requirements() {
    for (name, image, seconds, cost, frames) in [
        (
            "Chem_Upgrade_GLAAnthraxGamma",
            "SUAnthraxGamma",
            60,
            1500,
            1800,
        ),
        ("Demo_Upgrade_SuicideBomb", "SUSuicideAttk", 30, 2000, 900),
        ("AirF_Upgrade_StealthComanche", "SASteaUpg", 30, 1500, 900),
    ] {
        let file = fixture(&format!(
            "Object Producer\nCommandSet=Commands\nEnd\nCommandSet Commands\n1=Research\n2=Research\nEnd\nCommandButton Research\nCommand=PLAYER_UPGRADE\nUpgrade={name}\nButtonImage={image}\nScience=EligibleScience\nOptions=IGNORES_UNDERPOWERED\nEnd\nUpgrade {name}\nBuildTime={seconds}\nBuildCost={cost}\nButtonImage={image}\nEnd\n"
        ));
        let object = definition(std::slice::from_ref(&file), "Object", "Producer").unwrap();
        let research = load(std::slice::from_ref(&file), object).unwrap();
        assert_eq!(research.len(), 1, "{name} must be offered once");
        let research = &research[0];
        assert_eq!(research.name, name);
        assert_eq!(research.cost, cost);
        assert_eq!(research.frames, frames);
        assert!(research.player);
        assert_eq!(research.sciences, ["EligibleScience"]);
        assert!(research.ignores_underpowered);
    }
}

#[test]
fn demolition_command_set_upgrade_preserves_research_in_both_alternate_sets() {
    let file = fixture(
        "Object Producer\nCommandSet=Initial\nBehavior=CommandSetUpgrade Demo\nTriggeredBy=Demo_Upgrade_SuicideBomb\nCommandSet=Upgraded\nTriggerAlt=Upgrade_Alternate\nCommandSetAlt=Alternate\nEnd\nEnd\nCommandSet Initial\nEnd\nCommandSet Upgraded\n1=Shells\nEnd\nCommandSet Alternate\n1=Beta\nEnd\nCommandButton Shells\nCommand=PLAYER_UPGRADE\nUpgrade=Upgrade_GLAToxinShells\nButtonImage=Shells\nEnd\nCommandButton Beta\nCommand=PLAYER_UPGRADE\nUpgrade=Upgrade_GLAAnthraxBeta\nButtonImage=Beta\nEnd\nUpgrade Upgrade_GLAToxinShells\nBuildTime=30\nBuildCost=1000\nButtonImage=Shells\nEnd\nUpgrade Upgrade_GLAAnthraxBeta\nBuildTime=60\nBuildCost=2500\nButtonImage=Beta\nEnd\n",
    );
    let object = definition(std::slice::from_ref(&file), "Object", "Producer").unwrap();
    let research = load(std::slice::from_ref(&file), object).unwrap();
    let names: Vec<_> = research
        .iter()
        .map(|research| research.name.as_str())
        .collect();
    assert_eq!(names, ["Upgrade_GLAToxinShells", "Upgrade_GLAAnthraxBeta"]);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/research/tests/installed_tests.rs"
));

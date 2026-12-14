use super::super::{blocks, definition, field, finite_number, scalar, text};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use generals_sim::skirmish::Research;
use std::error::Error;

pub(in crate::skirmish_data) fn load(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<Vec<Research>, Box<dyn Error>> {
    let Some(set) = field(&object.lines, 0, "CommandSet") else {
        return Ok(Vec::new());
    };
    let mut sets = vec![definition(files, "CommandSet", scalar(set)?)?];
    for module in blocks(&object.lines, 0, "Behavior")? {
        if module[0]
            .tokens
            .get(1)
            .is_none_or(|name| name != "CommandSetUpgrade")
            || !field(module, 1, "TriggeredBy").is_some_and(|line| {
                line.tokens
                    .iter()
                    .skip(1)
                    .any(|name| super::super::upgrades::supported(name))
            })
        {
            continue;
        }
        for key in ["CommandSet", "CommandSetAlt"] {
            if let Some(set) = field(module, 1, key) {
                sets.push(definition(files, "CommandSet", scalar(set)?)?);
            }
        }
    }
    let mut result = Vec::new();
    for line in sets.iter().flat_map(|set| &set.lines) {
        if line.depth != Some(0) || line.tokens.len() != 2 || line.tokens[0].parse::<u32>().is_err()
        {
            continue;
        }
        let button = definition(files, "CommandButton", &line.tokens[1])?;
        if !matches!(
            text(&button.lines, 0, "Command")?,
            "PLAYER_UPGRADE" | "OBJECT_UPGRADE"
        ) {
            continue;
        }
        let name = text(&button.lines, 0, "Upgrade")?;
        if result
            .iter()
            .any(|research: &Research| research.name == name)
        {
            continue;
        }
        if ![
            "Upgrade_InfantryCaptureBuilding",
            "Upgrade_ChinaRadar",
            "Upgrade_Nationalism",
        ]
        .contains(&name)
            && !super::super::upgrades::supported(name)
            && !super::super::overlord::supported(name)
            && !super::super::drones::supported(name)
            && !super::super::helix::supported(name)
        {
            continue;
        }
        let upgrade = &definition(files, "Upgrade", name)?.lines;
        let seconds = finite_number(text(upgrade, 0, "BuildTime")?)?;
        if seconds <= 0.0 || seconds * LOGIC_FRAMES_PER_SECOND_REAL > f32::from(u16::MAX) {
            return Err("unsupported upgrade duration".into());
        }
        // UpgradeTemplate::calcTimeToBuild truncates seconds*30 and ignores power.
        let frames = (seconds * LOGIC_FRAMES_PER_SECOND_REAL)
            .trunc()
            .to_string()
            .parse()?;
        let player = match field(upgrade, 0, "Type")
            .map(scalar)
            .transpose()?
            .unwrap_or("PLAYER")
        {
            "PLAYER" => true,
            "OBJECT" => false,
            _ => return Err("invalid upgrade type".into()),
        };
        if text(upgrade, 0, "ButtonImage")? != text(&button.lines, 0, "ButtonImage")? {
            return Err("upgrade queue image differs from its command image".into());
        }
        let sciences = field(&button.lines, 0, "Science")
            .map_or_else(Vec::new, |line| line.tokens[1..].to_vec());
        let ignores_underpowered = field(&button.lines, 0, "Options").is_some_and(|line| {
            line.tokens[1..]
                .iter()
                .any(|option| option == "IGNORES_UNDERPOWERED")
        });
        result.push(Research {
            sciences,
            ignores_underpowered,
            name: name.into(),
            cost: text(upgrade, 0, "BuildCost")?.parse()?,
            frames,
            player,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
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
}

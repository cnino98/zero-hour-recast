//! Source-authored Overlord/Helix OCL and optional command-upgrade bindings.
use super::super::{blocks, definition, field, number, scalar, text};
use generals_assets::content::{ContentFile, Declaration};
use generals_sim::skirmish::overlord::{Propaganda, Upgrade};
use std::error::Error;

pub(in crate::skirmish_data) fn supported(name: &str) -> bool {
    matches!(
        name,
        "Upgrade_ChinaOverlordGattlingCannon"
            | "Upgrade_ChinaOverlordBattleBunker"
            | "Upgrade_ChinaOverlordPropagandaTower"
            | "Upgrade_ChinaSubliminalMessaging"
    )
}

pub(in crate::skirmish_data) fn upgrades(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<Vec<Upgrade>, Box<dyn Error>> {
    let modules = blocks(&object.lines, 0, "Behavior")?;
    if !modules.iter().any(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|family| matches!(family.as_str(), "OverlordContain" | "HelixContain"))
    }) {
        return Ok(Vec::new());
    }
    let mut upgrades = Vec::new();
    for module in &modules {
        if module[0]
            .tokens
            .get(1)
            .is_none_or(|name| name != "ObjectCreationUpgrade")
        {
            continue;
        }
        let trigger = text(module, 1, "TriggeredBy")?;
        if !supported(trigger) && !super::super::helix::supported(trigger) {
            continue;
        }
        let ocl = definition(
            files,
            "ObjectCreationList",
            text(module, 1, "UpgradeObject")?,
        )?;
        let creates = blocks(&ocl.lines, 0, "CreateObject")?;
        if creates.len() != 1
            || text(creates[0], 1, "Count")? != "1"
            || text(creates[0], 1, "ContainInsideSourceObject")? != "Yes"
            || field(creates[0], 1, "ObjectNames").is_none_or(|line| line.tokens.len() != 2)
        {
            return Err("unsupported attachment creation list".into());
        }
        let command_set = modules
            .iter()
            .find(|candidate| {
                candidate[0]
                    .tokens
                    .get(1)
                    .is_some_and(|name| name == "CommandSetUpgrade")
                    && field(candidate, 1, "TriggeredBy")
                        .and_then(|line| line.tokens.get(1))
                        .is_some_and(|name| name == trigger)
            })
            .map(|command| text(command, 1, "CommandSet").map(String::from))
            .transpose()?;
        upgrades.push(Upgrade {
            trigger: trigger.into(),
            conflicts: field(module, 1, "ConflictsWith")
                .map_or_else(Vec::new, |line| line.tokens[1..].to_vec()),
            object: text(creates[0], 1, "ObjectNames")?.into(),
            command_set,
        });
    }
    Ok(upgrades)
}

pub(in crate::skirmish_data) fn bone(
    object: &Declaration,
) -> Result<Option<String>, Box<dyn Error>> {
    for draw in blocks(&object.lines, 0, "Draw")? {
        if draw[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "W3DDependencyModelDraw")
        {
            return Ok(Some(text(draw, 1, "AttachToBoneInContainer")?.into()));
        }
    }
    Ok(None)
}

pub(in crate::skirmish_data) fn propaganda(
    object: &Declaration,
) -> Result<Option<Propaganda>, Box<dyn Error>> {
    for module in blocks(&object.lines, 0, "Behavior")? {
        if module[0]
            .tokens
            .get(1)
            .is_none_or(|name| name != "PropagandaTowerBehavior")
        {
            continue;
        }
        let percent = |key| -> Result<f32, Box<dyn Error>> {
            Ok(super::super::finite_number(text(module, 1, key)?.trim_end_matches('%'))? / 100.0)
        };
        return Ok(Some(Propaganda {
            radius: number(module, 1, "Radius")?,
            delay: super::super::duration_frames(
                field(module, 1, "DelayBetweenUpdates").ok_or("missing propaganda delay")?,
            )?,
            heal: [
                percent("HealPercentEachSecond")?,
                percent("UpgradedHealPercentEachSecond")?,
            ],
            upgrade: text(module, 1, "UpgradeRequired")?.into(),
            pulse: [
                text(module, 1, "PulseFX")?.into(),
                text(module, 1, "UpgradedPulseFX")?.into(),
            ],
            affects_self: field(module, 1, "AffectsSelf")
                .map(scalar)
                .transpose()?
                .is_some_and(|value| value.eq_ignore_ascii_case("Yes")),
        }));
    }
    Ok(None)
}

pub(in crate::skirmish_data) fn thresholds(
    files: &[ContentFile],
) -> Result<[f32; 2], Box<dyn Error>> {
    let game = &definition(files, "GameData", "")?.lines;
    Ok([
        super::super::optional_number(game, "UnitDamagedThreshold", 0.5)?,
        super::super::optional_number(game, "UnitReallyDamagedThreshold", 0.1)?,
    ])
}

#[cfg(test)]
mod tests {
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
}

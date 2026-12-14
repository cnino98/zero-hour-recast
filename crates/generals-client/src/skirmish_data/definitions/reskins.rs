use super::super::blocks;
#[cfg(test)]
use super::super::definition;
use generals_assets::content::{ContentFile, ContentLine, Declaration};
use std::error::Error;

pub(in crate::skirmish_data) fn parent(files: &[ContentFile], name: &str) -> Option<String> {
    files
        .iter()
        .flat_map(|file| &file.declarations)
        .find(|declaration| declaration.kind == "ObjectReskin" && declaration.name == name)
        .and_then(|declaration| declaration.parent.clone())
}

pub(in crate::skirmish_data) fn resolve(files: &mut [ContentFile]) -> Result<(), Box<dyn Error>> {
    // ThingFactory::parseObjectDefinition copies an already parsed parent. Keep
    // the authored descriptors for reskinnedFrom identity and effective metadata.
    let mut parents = std::collections::BTreeMap::new();
    let mut resolved: Vec<Declaration> = Vec::new();
    for file in files.iter() {
        for declaration in &file.declarations {
            match declaration.kind.as_str() {
                "Object" => {
                    if parents
                        .insert(declaration.name.as_str(), declaration)
                        .is_some()
                        || resolved.iter().any(|entry| entry.name == declaration.name)
                    {
                        return Err(
                            format!("duplicate object definition: {}", declaration.name).into()
                        );
                    }
                }
                "ObjectReskin" => {
                    validate(declaration)?;
                    if parents.contains_key(declaration.name.as_str())
                        || resolved.iter().any(|entry| entry.name == declaration.name)
                    {
                        return Err(
                            format!("duplicate object definition: {}", declaration.name).into()
                        );
                    }
                    let parent = declaration
                        .parent
                        .as_deref()
                        .ok_or("reskin parent missing")?;
                    let base = parents
                        .get(parent)
                        .copied()
                        .or_else(|| resolved.iter().find(|entry| entry.name == parent))
                        .ok_or_else(|| {
                            format!(
                                "{} requires earlier reskin parent {parent}",
                                declaration.name
                            )
                        })?;
                    resolved.push(inherit(base, declaration)?);
                }
                _ => {}
            }
        }
    }
    if let Some(file) = files.first_mut() {
        file.declarations.extend(resolved);
    }
    Ok(())
}

pub(in crate::skirmish_data) fn validate(child: &Declaration) -> Result<(), String> {
    // Core ThingTemplate::s_objectReskinFieldParseTable: appearance plus the
    // Zero Hour rebuild-hole type limits; gameplay fields are not accepted.
    for line in &child.lines {
        if line.depth == Some(0)
            && !matches!(
                line.tokens.first().map(String::as_str),
                Some(
                    "Draw"
                        | "End"
                        | "Geometry"
                        | "GeometryMajorRadius"
                        | "GeometryMinorRadius"
                        | "GeometryHeight"
                        | "GeometryIsSmall"
                        | "FenceWidth"
                        | "FenceXOffset"
                        | "MaxSimultaneousOfType"
                        | "MaxSimultaneousLinkKey"
                )
            )
        {
            return Err(format!(
                "{}: invalid reskin field {:?} at {}",
                child.name,
                line.tokens.first(),
                line.line
            ));
        }
    }
    Ok(())
}

fn inherit(base: &Declaration, child: &Declaration) -> Result<Declaration, Box<dyn Error>> {
    let replaces_draw = !blocks(&child.lines, 0, "Draw")?.is_empty();
    let mut lines = Vec::new();
    let mut skip = false;
    for source in base.lines.iter().take(base.lines.len().saturating_sub(1)) {
        if replaces_draw
            && source.depth == Some(0)
            && source.tokens.first().is_some_and(|key| key == "Draw")
        {
            skip = true;
        }
        let replaced = source.depth == Some(0)
            && source.tokens.first().is_some_and(|key| {
                key != "Draw"
                    && key != "End"
                    && child
                        .lines
                        .iter()
                        .any(|line| line.depth == Some(0) && line.tokens.first() == Some(key))
            });
        if !skip && !replaced {
            lines.push(copy_line(source));
        }
        if skip && source.depth == Some(0) && source.tokens == ["End"] {
            skip = false;
        }
    }
    lines.extend(child.lines.iter().map(copy_line));
    Ok(Declaration {
        kind: "Object".into(),
        name: child.name.clone(),
        parent: None,
        line: child.line,
        header: copy_line(&child.header),
        lines,
    })
}

fn copy_line(line: &ContentLine) -> ContentLine {
    ContentLine {
        line: line.line,
        tokens: line.tokens.clone(),
        raw: line.raw.clone(),
        assigned: line.assigned,
        depth: line.depth,
    }
}

#[cfg(test)]
mod general_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};
    use std::fmt::Write;

    #[test]
    fn toxin_reskins_replace_draw_and_preserve_original_lifetime_body_and_deaths() {
        let mut source = String::from(
            "Object ToxicInfantry\nDraw=W3DModelDraw DrawTag\nDefaultConditionState\nModel=FixtureBaseMesh\nEnd\nEnd\nBody=ActiveBody BodyTag\nMaxHealth=47\nEnd\nBehavior=PhysicsBehavior PhysicsTag\nMass=5\nEnd\nBehavior=LifetimeUpdate LifetimeTag\nMinLifetime=3100\nMaxLifetime=3100\nEnd\nBehavior=SlowDeathBehavior DeathTag\nSinkDelay=4700\nDestructionDelay=9700\nEnd\nBehavior=FXListDie EffectTag\nDeathTypes=ALL -CRUSHED -SPLATTED\nDeathFX=FixtureDeathFx\nEnd\nGeometry=CYLINDER\nGeometryMajorRadius=3\nEnd\n",
        );
        for (name, model) in super::super::super::death_lifecycle::TOXIC
            .iter()
            .zip(["FixtureVariantA", "FixtureVariantB"])
        {
            writeln!(source, "ObjectReskin {name} ToxicInfantry\nDraw=W3DModelDraw DrawTag\nDefaultConditionState\nModel={model}\nAnimationSpeedFactorRange=0.9 1.3\nAnimationMode=ONCE\nEnd\nEnd\nEnd").unwrap();
        }
        let mut files = vec![
            content::scan(Asset {
                path: "object/system.ini".into(),
                origin: "authored represented toxin inheritance".into(),
                bytes: source.into_bytes(),
            })
            .unwrap(),
        ];
        resolve(&mut files).unwrap();
        for (name, model) in super::super::super::death_lifecycle::TOXIC
            .iter()
            .zip(["FixtureVariantA", "FixtureVariantB"])
        {
            let child = definition(&files, "Object", name).unwrap();
            let draws = blocks(&child.lines, 0, "Draw").unwrap();
            assert_eq!(draws.len(), 1);
            assert_eq!(
                super::super::super::text(draws[0], 2, "Model").unwrap(),
                model
            );
            let body = blocks(&child.lines, 0, "Body").unwrap();
            assert_eq!(
                super::super::super::text(body[0], 1, "MaxHealth").unwrap(),
                "47"
            );
            let modules = blocks(&child.lines, 0, "Behavior").unwrap();
            assert_eq!(modules.len(), 4);
            assert_eq!(
                super::super::super::text(modules[1], 1, "MinLifetime").unwrap(),
                "3100"
            );
            assert_eq!(
                super::super::super::text(modules[2], 1, "DestructionDelay").unwrap(),
                "9700"
            );
            assert_eq!(
                super::super::super::text(modules[3], 1, "DeathFX").unwrap(),
                "FixtureDeathFx"
            );
            assert_eq!(
                super::super::super::text(&child.lines, 0, "GeometryMajorRadius").unwrap(),
                "3"
            );
        }
    }

    #[test]
    fn scud_reskins_replace_only_draws_and_preserve_original_missile_modules() {
        let mut files = vec![content::scan(Asset {
            path: "weaponobjects.ini".into(), origin: "authored represented missile inheritance".into(),
            bytes: b"Object SCUDMissile\nDraw=W3DModelDraw DrawTag\nDefaultConditionState\nModel=FixtureMissileBase\nEnd\nEnd\nBehavior=MissileAIUpdate BodyTag\nFuelLifetime=10000\nEnd\nBehavior=WeaponBonusUpgrade EffectTag\nTriggeredBy=Upgrade_GLAAPRockets\nEnd\nGeometry=Cylinder\nGeometryMajorRadius=4\nGeometryHeight=4\nEnd\nObjectReskin SCUDMissilePlusOne SCUDMissile\nDraw=W3DModelDraw DrawTag\nDefaultConditionState\nModel=FixtureMissileA\nEnd\nEnd\nEnd\nObjectReskin SCUDMissilePlusTwo SCUDMissile\nDraw=W3DModelDraw DrawTag\nDefaultConditionState\nModel=FixtureMissileB\nEnd\nEnd\nEnd\n".to_vec(),
        }).unwrap()];
        resolve(&mut files).unwrap();
        for (name, model) in [
            ("SCUDMissilePlusOne", "FixtureMissileA"),
            ("SCUDMissilePlusTwo", "FixtureMissileB"),
        ] {
            let child = definition(&files, "Object", name).unwrap();
            let draws = blocks(&child.lines, 0, "Draw").unwrap();
            assert_eq!(draws.len(), 1);
            assert_eq!(
                super::super::super::text(draws[0], 2, "Model").unwrap(),
                model
            );
            let modules = blocks(&child.lines, 0, "Behavior").unwrap();
            assert_eq!(modules.len(), 2);
            assert_eq!(
                super::super::super::text(modules[0], 1, "FuelLifetime").unwrap(),
                "10000"
            );
            assert_eq!(
                super::super::super::text(modules[1], 1, "TriggeredBy").unwrap(),
                "Upgrade_GLAAPRockets"
            );
            assert_eq!(
                super::super::super::text(&child.lines, 0, "GeometryMajorRadius").unwrap(),
                "4"
            );
        }
    }

    #[test]
    fn technical_reskin_replaces_both_draws_and_geometry_without_losing_transport() {
        let mut files = vec![content::scan(Asset {
            path: "glavehicle.ini".into(), origin: "Technical source inheritance".into(),
            bytes: b"Object GLAVehicleTechnicalChassisOne\nDraw=W3DTruckDraw Body\nDefaultConditionState\nModel=Truck\nEnd\nEnd\nDraw=W3DModelDraw Gunner\nDefaultConditionState\nModel=Soldier\nEnd\nEnd\nGeometry=BOX\nGeometryMajorRadius=13\nGeometryMinorRadius=6\nBehavior=TransportContain Cargo\nSlots=5\nEnd\nEnd\nObjectReskin GLAVehicleTechnicalChassisTwo GLAVehicleTechnicalChassisOne\nDraw=W3DTruckDraw Body\nDefaultConditionState\nModel=Van\nEnd\nEnd\nDraw=W3DModelDraw Gunner\nDefaultConditionState\nModel=Soldier2\nEnd\nEnd\nGeometryMajorRadius=14\nEnd\n".to_vec(),
        }).unwrap()];
        resolve(&mut files).unwrap();
        let child = definition(&files, "Object", "GLAVehicleTechnicalChassisTwo").unwrap();
        assert_eq!(blocks(&child.lines, 0, "Draw").unwrap().len(), 2);
        assert_eq!(
            super::super::super::number(&child.lines, 0, "GeometryMajorRadius")
                .unwrap()
                .to_bits(),
            14.0_f32.to_bits()
        );
        assert_eq!(
            super::super::super::number(&child.lines, 0, "GeometryMinorRadius")
                .unwrap()
                .to_bits(),
            6.0_f32.to_bits()
        );
        let behavior = blocks(&child.lines, 0, "Behavior").unwrap();
        assert_eq!(
            super::super::super::text(behavior[0], 1, "Slots").unwrap(),
            "5"
        );
        assert_eq!(
            parent(&files, &child.name).as_deref(),
            Some("GLAVehicleTechnicalChassisOne")
        );
    }

    #[test]
    fn reskin_replaces_draws_and_retains_nested_module_boundaries() {
        let mut files = vec![content::scan(Asset {
            path: "fixture.ini".into(), origin: "fixture".into(), bytes: b"Object GLAHole\nDraw = W3DModelDraw Original\nDefaultConditionState\nModel = Old\nEnd\nEnd\nPrerequisites\nObject = GLACommandCenter\nEnd\nBehavior = RebuildHoleBehavior Rebuild\nWorkerObjectName = GLAInfantryWorker\nEnd\nEnd\nObjectReskin GLAHoleBarracks GLAHole\nDraw = W3DModelDraw Replacement\nDefaultConditionState\nModel = New\nEnd\nEnd\nEnd\n".to_vec(),
        }).unwrap()];
        resolve(&mut files).unwrap();
        let child = definition(&files, "Object", "GLAHoleBarracks").unwrap();
        assert_eq!(blocks(&child.lines, 0, "Draw").unwrap().len(), 1);
        let prerequisites = super::super::super::support::prerequisites(&child.lines).unwrap();
        assert_eq!(prerequisites.objects, vec![vec!["GLACommandCenter"]]);
        let behavior = blocks(&child.lines, 0, "Behavior").unwrap();
        assert_eq!(behavior.len(), 1);
        assert_eq!(
            super::super::super::text(behavior[0], 1, "WorkerObjectName").unwrap(),
            "GLAInfantryWorker"
        );
        assert!(
            !child
                .lines
                .iter()
                .any(|line| line.tokens.iter().any(|token| token == "Old"))
        );
    }
    #[test]
    fn every_represented_hole_resolves_its_original_parent_and_replacement_draws() {
        let mut source = String::from(
            "Object GLAHole\nBehavior=RebuildHoleBehavior Rebuild\nWorkerObjectName=GLAInfantryWorker\nEnd\nEnd\n",
        );
        let holes: Vec<_> = super::super::super::ROSTER
            .iter()
            .copied()
            .filter(|(name, _, _)| name.starts_with("GLAHole"))
            .map(|(name, _, _)| name)
            .collect();
        for name in &holes {
            writeln!(source, "ObjectReskin {name} GLAHole\nDraw=W3DModelDraw Replacement\nConditionState=NONE\nModel=UBHole\nEnd\nEnd\nEnd").unwrap();
        }
        let mut files = vec![
            content::scan(Asset {
                path: "factionbuilding.ini".into(),
                origin: "original hole inheritance fixture".into(),
                bytes: source.into_bytes(),
            })
            .unwrap(),
        ];
        resolve(&mut files).unwrap();
        assert!(holes.contains(&"GLAHoleStingerSite"));
        assert!(holes.contains(&"GLAHoleScudStorm"));
        for name in holes {
            let child = definition(&files, "Object", name).unwrap();
            assert!(child.parent.is_none());
            assert_eq!(blocks(&child.lines, 0, "Draw").unwrap().len(), 1);
            assert_eq!(blocks(&child.lines, 0, "Behavior").unwrap().len(), 1);
        }
    }

    #[test]
    fn scud_hole_reskin_keeps_rebuild_and_uses_superweapon_link_and_both_draws() {
        use super::super::super::support::{max_simultaneous, max_simultaneous_link};
        use generals_sim::skirmish::TypeLimit;
        let mut files = vec![content::scan(Asset {
            path: "factionbuilding.ini".into(),
            origin: "Scud Storm hole inheritance fixture".into(),
            bytes: b"Object GLAHole\nMaxSimultaneousOfType=2\nMaxSimultaneousLinkKey=Hole\nBehavior=RebuildHoleBehavior Rebuild\nWorkerObjectName=GLAInfantryWorker\nEnd\nEnd\nObjectReskin GLAHoleScudStorm GLAHole\nDraw=W3DModelDraw Hole\nConditionState=NONE\nModel=UBHole\nEnd\nEnd\nDraw=W3DModelDraw Rubble\nConditionState=NONE\nModel=UBScudStrm_R\nEnd\nEnd\nMaxSimultaneousOfType=DeterminedBySuperweaponRestriction\nMaxSimultaneousLinkKey=Superweapon\nEnd\n".to_vec(),
        }).unwrap()];
        resolve(&mut files).unwrap();
        let child = definition(&files, "Object", "GLAHoleScudStorm").unwrap();
        assert_eq!(parent(&files, &child.name).as_deref(), Some("GLAHole"));
        assert_eq!(blocks(&child.lines, 0, "Draw").unwrap().len(), 2);
        assert_eq!(blocks(&child.lines, 0, "Behavior").unwrap().len(), 1);
        assert!(matches!(
            max_simultaneous(&child.lines).unwrap(),
            TypeLimit::Superweapon
        ));
        assert_eq!(
            max_simultaneous_link(&child.lines).unwrap().as_deref(),
            Some("Superweapon")
        );
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/reskins/tests/installed_tests.rs"
    ));
}

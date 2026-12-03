//! Installed primary rifle `FireFX`, including the original HEROIC override.
use super::{Rifle, TracerRules, WeaponFx};
use crate::skirmish_data::{blocks, definition, field, finite_number, fx_definition, scalar};
use generals_assets::{
    content::{ContentFile, ContentLine},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use generals_sim::skirmish::UnitType;
use std::error::Error;

pub fn load(assets: &VirtualAssets, types: &[UnitType]) -> Result<WeaponFx, Box<dyn Error>> {
    let selected: Vec<_> = types.iter().map(|unit| unit.name.as_str()).collect();
    let (files, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
    let mut rifles = Vec::new();
    for unit in types {
        let mut slots = Vec::new();
        for slot in 0..unit.weapon_template_count() {
            let rifle = unit
                .weapon_template(slot)
                .filter(|rules| !rules.name.is_empty())
                .map(|rules| rifle(&files, rules))
                .transpose()?
                .flatten();
            slots.push(rifle);
        }
        rifles.push(slots);
    }
    Ok(WeaponFx {
        ropes: super::rope::Ropes::new(),
        rifles,
        pending: Vec::new(),
        recorded: None,
    })
}

// Weapon.cpp chooses the authored veterancy FX; FXList executes each Tracer nugget.
fn rifle(
    files: &[ContentFile],
    rules: &generals_sim::skirmish::WeaponRules,
) -> Result<Option<Rifle>, Box<dyn Error>> {
    let weapon = &definition(files, "Weapon", &rules.name)?.lines;
    let normal = field(weapon, 0, "FireFX")
        .map(scalar)
        .transpose()?
        .unwrap_or("NONE");
    let heroic = field(weapon, 0, "VeterancyFireFX")
        .map(|line| {
            if line.tokens.len() != 3 || line.tokens[1] != "HEROIC" {
                return Err("unsupported rifle VeterancyFireFX".into());
            }
            Ok::<_, Box<dyn Error>>(line.tokens[2].as_str())
        })
        .transpose()?
        .unwrap_or(normal);
    let normal = tracer(files, normal)?;
    let heroic = tracer(files, heroic)?;
    Ok((normal.is_some() || heroic.is_some()).then_some(Rifle {
        normal,
        heroic,
        weapon_speed: rules.speed * (1.0 / LOGIC_FRAMES_PER_SECOND_REAL),
    }))
}

fn tracer(files: &[ContentFile], name: &str) -> Result<Option<TracerRules>, Box<dyn Error>> {
    if name.eq_ignore_ascii_case("NONE") {
        return Ok(None);
    }
    let fx = fx_definition(files, name)?.ok_or_else(|| format!("missing FXList {name}"))?;
    let tracers = blocks(&fx.lines, 0, "Tracer")?;
    if tracers.is_empty() {
        return Ok(None);
    }
    if tracers.len() != 1 {
        return Err(format!("{name}: expected one authored tracer").into());
    }
    let lines = tracers[0];
    let template = field(lines, 1, "TracerName")
        .map(scalar)
        .transpose()?
        .unwrap_or("GenericTracer");
    let object = definition(files, "Object", template)?;
    let draw = blocks(&object.lines, 0, "Draw")?;
    if draw.len() != 1
        || draw[0][0]
            .tokens
            .get(1)
            .is_none_or(|name| name != "W3DTracerDraw")
    {
        return Err(format!("{template}: unsupported tracer draw module").into());
    }
    rules(lines).map(Some)
}

fn rules(lines: &[ContentLine]) -> Result<TracerRules, Box<dyn Error>> {
    let rules = TracerRules {
        speed: number(lines, 1, "Speed", 0.0)? * (1.0 / LOGIC_FRAMES_PER_SECOND_REAL),
        decay_at: number(lines, 1, "DecayAt", 1.0)?,
        length: number(lines, 1, "Length", 10.0)?,
        width: number(lines, 1, "Width", 1.0)?,
        probability: number(lines, 1, "Probability", 1.0)?,
        color: field(lines, 1, "Color")
            .map(color)
            .transpose()?
            .unwrap_or([1.0; 3]),
    };
    if rules.speed < 0.0
        || rules.decay_at <= 0.0
        || rules.length <= 0.0
        || rules.width <= 0.0
        || !(0.0..=1.0).contains(&rules.probability)
    {
        return Err("unsupported nonpositive tracer dimensions/speed/decay or probability".into());
    }
    Ok(rules)
}

fn number(
    lines: &[ContentLine],
    depth: u32,
    key: &str,
    default: f32,
) -> Result<f32, Box<dyn Error>> {
    field(lines, depth, key)
        .map(|line| finite_number(scalar(line)?))
        .transpose()
        .map(|value| value.unwrap_or(default))
}

fn color(line: &ContentLine) -> Result<[f32; 3], Box<dyn Error>> {
    // INI::parseRGBColor uses colon as a separator and divides bytes by 255.
    let values = line.tokens[1..]
        .iter()
        .flat_map(|token| token.split(':'))
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();
    if values.len() != 6 || values[0] != "R" || values[2] != "G" || values[4] != "B" {
        return Err("invalid tracer RGB color".into());
    }
    let mut result = [0.0; 3];
    for (index, value) in result.iter_mut().enumerate() {
        *value = f32::from(values[index * 2 + 1].parse::<u8>()?) / 255.0;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::rules;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn authored_tracer_scales_velocity_and_rgb_but_not_dimensions() {
        let file = content::scan(Asset {
            path: "fxlist.ini".into(), origin: "fixture".into(),
            bytes: b"FXList Rifle\nTracer\nSpeed=600\nLength=10\nWidth=0.3\nColor=R:255 G:128 B:0\nProbability=0.5\nDecayAt=1\nEnd\nEnd".to_vec(),
        }).unwrap();
        let rules = rules(&file.declarations[0].lines).unwrap();
        assert_eq!(rules.speed.to_bits(), (600.0_f32 * (1.0 / 30.0)).to_bits());
        assert_eq!(rules.width.to_bits(), 0.3_f32.to_bits());
        assert_eq!(rules.length.to_bits(), 10.0_f32.to_bits());
        assert_eq!(
            rules.color.map(f32::to_bits),
            [1.0_f32, 128.0 / 255.0, 0.0].map(f32::to_bits)
        );
    }

    #[test]
    fn malformed_tracer_cannot_enter_nonfinite_render_lifecycle() {
        for input in [
            "Width=-1",
            "Speed=NaN",
            "Probability=1.1",
            "Color=R:256 G:0 B:0",
        ] {
            let file = content::scan(Asset {
                path: "fxlist.ini".into(),
                origin: "fixture".into(),
                bytes: format!("FXList Rifle\nTracer\n{input}\nEnd\nEnd").into_bytes(),
            })
            .unwrap();
            assert!(rules(&file.declarations[0].lines).is_err());
        }
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/weapon_fx/data/tests/installed_items.rs"
    ));
}

#[cfg(test)]
mod general_tests {
    use super::*;
    #[cfg(local_validation)]
    use generals_sim::skirmish::Faction;

    #[test]
    fn non_tracer_fx_and_explicit_none_remain_absent() {
        let file = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
            path: "fxlist.ini".into(),
            origin: "fixture".into(),
            bytes: b"FXList NoTracer\nLightPulse\nRadius=10\nEnd\nEnd".to_vec(),
        })
        .unwrap();
        assert!(
            tracer(std::slice::from_ref(&file), "NoTracer")
                .unwrap()
                .is_none()
        );
        assert!(tracer(&[file], "NONE").unwrap().is_none());
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/weapon_fx/data/general_tests/installed_items.rs"
    ));
}

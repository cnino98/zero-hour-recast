use super::{OBJECTS, duration, firestorm};
use crate::skirmish_data::{blocks, field, scalar};
use generals_assets::content::{ContentLine, Declaration};
use generals_sim::skirmish::fire::{Body, Rules, Storm};
use std::error::Error;

pub(in crate::skirmish_data) fn rules(
    object: &Declaration,
) -> Result<Option<Rules>, Box<dyn Error>> {
    if !OBJECTS.contains(&object.name.as_str()) {
        return Ok(None);
    }
    let modules = blocks(&object.lines, 0, "Behavior")?;
    let find = |name| {
        modules
            .iter()
            .copied()
            .find(|module| module[0].tokens.get(1).is_some_and(|value| value == name))
    };
    let lifetime = find("DeletionUpdate")
        .or_else(|| find("LifetimeUpdate"))
        .ok_or("fire object lacks lifetime")?;
    let lifetime = [
        duration(lifetime, "MinLifetime", 0)?,
        duration(lifetime, "MaxLifetime", 0)?,
    ];
    if lifetime[1] < lifetime[0] {
        return Err("inverted fire object lifetime".into());
    }
    Ok(Some(Rules {
        ambient: field(&object.lines, 0, "SoundAmbient")
            .map(scalar)
            .transpose()?
            .unwrap_or("")
            .into(),
        body: match blocks(&object.lines, 0, "Body")?
            .first()
            .and_then(|module| module[0].tokens.get(1))
            .map(String::as_str)
        {
            Some("InactiveBody") => Body::Inactive,
            Some("ImmortalBody") => Body::Immortal,
            _ => return Err("untranslated fire object body".into()),
        },
        lifetime,
        initial_delay: find("FireWeaponUpdate")
            .map_or(Ok(0), |module| duration(module, "InitialDelay", 0))?,
        storm: find("FirestormDynamicGeometryInfoUpdate")
            .map(storm)
            .transpose()?,
    }))
}

fn storm(module: &[ContentLine]) -> Result<Storm, Box<dyn Error>> {
    let rules = firestorm::parse(module)?;
    if rules.geometry.transition == 0 {
        return Err("zero fire geometry transition".into());
    }
    Ok(Storm {
        geometry: rules.geometry,
        interval: rules.interval,
        damage: rules.damage,
        height: rules.height,
        // The object stores a compact list, while module instances retain slot indices.
        particles: rules.particles.into_iter().flatten().collect(),
        particle_height: rules.particle_height,
        effect: rules.effect,
        scorch: rules.scorch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn fire_object_and_module_agree_on_boolean_case_and_sparse_particle_slots() {
        let file = content::scan(Asset {
            path: "fire.ini".into(),
            origin: "fixture".into(),
            bytes: concat!(
                "Object FirestormSmall\nBody = InactiveBody BodyTag\nEnd\n",
                "Behavior = LifetimeUpdate LifetimeTag\nMaxLifetime = 5000\nEnd\n",
                "Behavior = FirestormDynamicGeometryInfoUpdate StormTag\n",
                "ReverseAtTransitionTime = yEs\nTransitionTime = 101\n",
                "ParticleSystem1 = NONE\nParticleSystem3 = Smoke\nParticleSystem16 = Embers\nEnd\nEnd\n"
            ).as_bytes().to_vec(),
        }).unwrap();
        let object = &file.declarations[0];
        let storm = rules(object).unwrap().unwrap().storm.unwrap();
        assert!(storm.geometry.reverse);
        assert_eq!(storm.geometry.transition, 4);
        assert_eq!(storm.particles, ["Smoke", "Embers"]);
        let modules = firestorm::load(object).unwrap();
        assert_eq!(modules.len(), 1);
        assert!(modules[0].geometry.reverse);
        assert!(modules[0].particles[0].is_none());
        assert_eq!(modules[0].particles[2].as_deref(), Some("Smoke"));
        assert_eq!(modules[0].particles[15].as_deref(), Some("Embers"));
    }
}

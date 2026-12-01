//! `Object::updateObjValuesFromMapProperties` ambient customization (SH 2bfaea60).
use super::{Declaration, MapObject, field};
use generals_assets::map::MapValue;
use generals_sim::skirmish::{MapLayout, MapWorldPlacement, map_ambient::Placement};
use std::error::Error;

pub(super) fn register(
    layout: &mut MapLayout,
    record: &MapObject,
    object: MapWorldPlacement,
    chain: &[&Declaration],
) -> Result<(), Box<dyn Error>> {
    let placement = parse(record, object, chain)?;
    if placement.name.is_some()
        || placement.enabled.is_some()
        || placement.customized
        || placement
            .sounds
            .iter()
            .any(|name| !name.is_empty() && !name.eq_ignore_ascii_case("NoSound"))
    {
        layout.ambient.push(placement);
    }
    Ok(())
}

fn parse(
    record: &MapObject,
    object: MapWorldPlacement,
    chain: &[&Declaration],
) -> Result<Placement, Box<dyn Error>> {
    let mut sounds = std::array::from_fn(|_| String::new());
    for (index, key) in [
        "SoundAmbient",
        "SoundAmbientDamaged",
        "SoundAmbientReallyDamaged",
        "SoundAmbientRubble",
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(tokens) = chain.iter().find_map(|item| field(item, key)) {
            sounds[index] = match tokens {
                [name] => name.clone(),
                _ => return Err(format!("{} has unsupported {key}", record.template).into()),
            };
        }
    }
    let name = match record.properties.get("objectSoundAmbient") {
        None => None,
        Some(MapValue::Ascii(name)) => Some(name.clone()),
        _ => return Err("objectSoundAmbient must be an ASCII event name".into()),
    };
    let customized = boolean(record, "objectSoundAmbientCustomized")?.unwrap_or(false);
    // An empty authored name is the native NoSound marker: all customization
    // knobs are ignored. They are also ignored unless Customized is true.
    let modify = customized && name.as_deref() != Some("");
    let mut result = Placement {
        object,
        sounds,
        name,
        customized,
        enabled: boolean(record, "objectSoundAmbientEnabled")?,
        looping: None,
        loop_count: None,
        min_volume: None,
        volume: None,
        min_range: None,
        max_range: None,
        priority: None,
    };
    if modify {
        result.looping = boolean(record, "objectSoundAmbientLooping")?;
        result.loop_count = super::neutral::property_int(record, "objectSoundAmbientLoopCount")?;
        result.min_volume = real(record, "objectSoundAmbientMinVolume")?;
        result.volume = real(record, "objectSoundAmbientVolume")?;
        result.min_range = real(record, "objectSoundAmbientMinRange")?;
        result.max_range = real(record, "objectSoundAmbientMaxRange")?;
        result.priority = super::neutral::property_int(record, "objectSoundAmbientPriority")?;
        if result
            .priority
            .is_some_and(|value| !(0..=4).contains(&value))
        {
            return Err("invalid custom ambient priority".into());
        }
    }
    Ok(result)
}

fn boolean(record: &MapObject, key: &str) -> Result<Option<bool>, Box<dyn Error>> {
    match record.properties.get(key) {
        None => Ok(None),
        Some(MapValue::Bool(value)) => Ok(Some(*value)),
        _ => Err(format!("{key} must be boolean").into()),
    }
}

fn real(record: &MapObject, key: &str) -> Result<Option<f32>, Box<dyn Error>> {
    match record.properties.get(key) {
        None => Ok(None),
        Some(MapValue::Real(value)) if value.is_finite() => Ok(Some(*value)),
        _ => Err(format!("{key} must be a finite real").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_ambient_preserves_native_fraction_and_ignores_inactive_knobs() {
        let mut record = MapObject {
            template: "AncientGiantBell".into(),
            position: [0.0; 3],
            angle: 0.0,
            flags: 0,
            properties: std::collections::BTreeMap::new(),
        };
        record
            .properties
            .insert("objectSoundAmbientCustomized".into(), MapValue::Bool(true));
        record
            .properties
            .insert("objectSoundAmbientVolume".into(), MapValue::Real(0.9));
        record
            .properties
            .insert("objectSoundAmbientMinRange".into(), MapValue::Real(230.0));
        let value = parse(&record, MapWorldPlacement::Object(0), &[]).unwrap();
        assert_eq!(value.volume.unwrap().to_bits(), 0.9_f32.to_bits());
        assert_eq!(value.min_range.unwrap().to_bits(), 230.0_f32.to_bits());
        record
            .properties
            .insert("objectSoundAmbientMinVolume".into(), MapValue::Real(0.2));
        assert_eq!(
            parse(&record, MapWorldPlacement::Object(0), &[])
                .unwrap()
                .min_volume
                .unwrap()
                .to_bits(),
            0.2_f32.to_bits()
        );
        record
            .properties
            .insert("objectSoundAmbient".into(), MapValue::Ascii(String::new()));
        assert!(
            parse(&record, MapWorldPlacement::Object(0), &[])
                .unwrap()
                .volume
                .is_none()
        );
        record.properties.remove("objectSoundAmbient");
        record
            .properties
            .insert("objectSoundAmbientCustomized".into(), MapValue::Bool(false));
        assert!(
            parse(&record, MapWorldPlacement::Object(0), &[])
                .unwrap()
                .volume
                .is_none()
        );
    }
}

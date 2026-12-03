//! Installed weapon-owned `W3DLaserDraw` pulse templates.
use super::{Binding, Template};
use crate::skirmish_data::{blocks, definition, duration_frames, field, number, scalar, unsigned};
use bevy::prelude::Image;
use generals_assets::{
    content::{self, ContentLine},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::UnitType;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

pub(super) fn bindings(
    assets: &VirtualAssets,
    templates: &[Template],
) -> Result<BTreeMap<String, Binding>, Box<dyn Error>> {
    let file = content::scan(assets.read("data/ini/weapon.ini")?)?;
    let mut bindings = BTreeMap::new();
    for declaration in file
        .declarations
        .iter()
        .filter(|declaration| declaration.kind == "Weapon")
    {
        let Some(line) = field(&declaration.lines, 0, "LaserName") else {
            continue;
        };
        let name = scalar(line)?;
        let Some(template) = templates.iter().position(|template| template.name == name) else {
            continue;
        };
        bindings.insert(
            declaration.name.clone(),
            Binding {
                template,
                bone: field(&declaration.lines, 0, "LaserBoneName")
                    .map(scalar)
                    .transpose()?
                    .unwrap_or("")
                    .into(),
            },
        );
    }
    Ok(bindings)
}

pub(super) fn load(
    assets: &VirtualAssets,
    catalog: &[UnitType],
) -> Result<Vec<Template>, Box<dyn Error>> {
    let weapons: BTreeSet<_> = catalog
        .iter()
        .flat_map(|unit| {
            (0..unit.weapon_template_count())
                .filter_map(|index| unit.weapon_template(index))
                .filter(|weapon| weapon.laser)
                .map(|weapon| weapon.name.as_str())
        })
        .collect();
    load_weapons(assets, &weapons.into_iter().collect::<Vec<_>>())
}

fn load_weapons(assets: &VirtualAssets, weapons: &[&str]) -> Result<Vec<Template>, Box<dyn Error>> {
    let source = [content::scan(assets.read("data/ini/weapon.ini")?)?];
    let names = weapons
        .iter()
        .map(|weapon| {
            let lines = &definition(&source, "Weapon", weapon)?.lines;
            scalar(field(lines, 0, "LaserName").ok_or("weapon pulse template missing")?)
        })
        .collect::<Result<BTreeSet<_>, Box<dyn Error>>>()?;
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let selected: Vec<_> = names.into_iter().collect();
    let (files, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
    selected
        .into_iter()
        .map(|name| {
            let lines = &definition(&files, "Object", name)?.lines;
            let draw = module(lines, "Draw", "W3DLaserDraw")?;
            let update = module(lines, "ClientUpdate", "LaserUpdate")?;
            let lifetimes: Vec<_> = blocks(lines, 0, "Behavior")?
                .into_iter()
                .filter(|block| {
                    block[0].tokens.get(1).is_some_and(|name| {
                        matches!(name.as_str(), "LifetimeUpdate" | "DeletionUpdate")
                    })
                })
                .collect();
            let [lifetime] = lifetimes.as_slice() else {
                return Err(
                    format!("{name}: weapon pulse requires one original lifetime module").into(),
                );
            };
            let image = crate::source_texture::load(
                assets,
                scalar(field(draw, 1, "Texture").ok_or("pulse texture missing")?)?,
            )?;
            let aspect = f32::from(u16::try_from(image.width())?)
                / f32::from(u16::try_from(image.height())?);
            let mut template = parse(name, draw, update, lifetime)?;
            template.aspect = aspect;
            if template.tile && template.tiling <= 0.0 {
                template.rows = if image.texture_descriptor.format.is_compressed() {
                    let pixels = crate::source_texture::ui_pixels(
                        assets,
                        scalar(field(draw, 1, "Texture").ok_or("pulse texture missing")?)?,
                        &image,
                    )?;
                    row_profile(&pixels)?
                } else {
                    row_profile(&image)?
                };
            }
            template.image = Some(image);
            Ok(template)
        })
        .collect()
}

fn module<'a>(
    lines: &'a [ContentLine],
    category: &str,
    name: &str,
) -> Result<&'a [ContentLine], Box<dyn Error>> {
    blocks(lines, 0, category)?
        .into_iter()
        .find(|block| block[0].tokens.get(1).is_some_and(|value| value == name))
        .ok_or_else(|| format!("laser pulse lacks {name}").into())
}

fn parse(
    name: &str,
    draw: &[ContentLine],
    update: &[ContentLine],
    lifetime: &[ContentLine],
) -> Result<Template, Box<dyn Error>> {
    let count = u16::try_from(unsigned(draw, 1, "NumBeams")?)?;
    if count == 0
        || field(draw, 1, "Segments")
            .map(|_| unsigned(draw, 1, "Segments"))
            .transpose()?
            .unwrap_or(1)
            != 1
        || field(draw, 1, "ArcHeight").is_some()
        || field(draw, 1, "MaxIntensityLifetime").is_some()
        || field(draw, 1, "FadeLifetime").is_some()
    {
        return Err(format!("unsupported laser pulse configuration {name}").into());
    }
    let widths = [
        number(draw, 1, "InnerBeamWidth")?,
        number(draw, 1, "OuterBeamWidth")?,
    ];
    if widths.iter().any(|width| *width <= 0.0) {
        return Err("nonpositive laser pulse width".into());
    }
    let inner =
        super::super::color(field(draw, 1, "InnerColor").ok_or("pulse inner color missing")?)?;
    let outer =
        super::super::color(field(draw, 1, "OuterColor").ok_or("pulse outer color missing")?)?;
    let min = duration_frames(field(lifetime, 1, "MinLifetime").ok_or("pulse lifetime missing")?)?;
    let max = duration_frames(field(lifetime, 1, "MaxLifetime").ok_or("pulse lifetime missing")?)?;
    if min > max {
        return Err("reversed weapon laser lifetime".into());
    }
    let mut particles = [String::new(), String::new()];
    for (destination, key) in particles
        .iter_mut()
        .zip(["MuzzleParticleSystem", "TargetParticleSystem"])
    {
        if let Some(line) = field(update, 1, key) {
            scalar(line)?.clone_into(destination);
        }
    }
    // W3DLaserDrawModuleData defaults: untiled, no scrolling, unit tiling scalar.
    let tile = match field(draw, 1, "Tile").map(scalar).transpose()? {
        None | Some("No") => false,
        Some("Yes") => true,
        Some(_) => return Err("invalid weapon pulse Tile boolean".into()),
    };
    Ok(Template {
        name: name.into(),
        tile,
        beams: (0..count)
            .rev()
            .map(|index| super::super::beam(index, count, widths, inner, outer))
            .collect(),
        particles,
        lifetime: [min, max],
        tiling: signed(draw, "TilingScalar", 1.0)?,
        scroll: signed(draw, "ScrollRate", 0.0)?,
        aspect: 1.0,
        rows: Vec::new(),
        image: None,
        material: None,
    })
}

fn signed(lines: &[ContentLine], key: &str, default: f32) -> Result<f32, Box<dyn Error>> {
    let Some(line) = field(lines, 1, key) else {
        return Ok(default);
    };
    let value: f32 = scalar(line)?.parse()?;
    if !value.is_finite() {
        return Err(format!("nonfinite laser pulse {key}").into());
    }
    Ok(value)
}

// Retain a small row summary for capture inspection; the original compressed
// image, mip chain and repeat/linear GPU sampler remain unchanged.
pub(super) fn row_profile(image: &Image) -> Result<Vec<[u8; 3]>, Box<dyn Error>> {
    let width = usize::try_from(image.width())?;
    let height = usize::try_from(image.height())?;
    let data = image
        .data
        .as_ref()
        .ok_or("pulse texture has no source pixels")?;
    if data.len() < width * height * 4 {
        return Err("pulse texture probe is not RGBA8".into());
    }
    Ok(data[..width * height * 4]
        .chunks_exact(width * 4)
        .map(|row| {
            let mut peak = [0; 3];
            for pixel in row.chunks_exact(4) {
                for axis in 0..3 {
                    peak[axis] = peak[axis].max(pixel[axis]);
                }
            }
            peak
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::virtual_assets::Asset;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/laser_beam/pulses/data/tests/installed_items.rs"
    ));

    #[test]
    fn pulse_preserves_negative_scroll_and_tiling_optional_target_particles_and_native_lifetime() {
        let file = content::scan(Asset {
            path: "pulse.ini".into(),
            origin: "original pulse fields".into(),
            bytes: b"Object Pulse\nDraw = W3DLaserDraw DrawTag\nNumBeams=4\nInnerBeamWidth=0.005\nOuterBeamWidth=10\nInnerColor=R:255 G:0 B:180 A:120\nOuterColor=R:100 G:0 B:100 A:100\nTile=Yes\nScrollRate=-2500\nSegments=1\nSegmentOverlapRatio=0\nTilingScalar=-3\nEnd\nClientUpdate=LaserUpdate UpdateTag\nMuzzleParticleSystem=PaladinPointDefenseLaserFlare\nEnd\nBehavior=LifetimeUpdate LifeTag\nMinLifetime=95\nMaxLifetime=95\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let lines = &file.declarations[0].lines;
        let template = parse(
            "Pulse",
            module(lines, "Draw", "W3DLaserDraw").unwrap(),
            module(lines, "ClientUpdate", "LaserUpdate").unwrap(),
            module(lines, "Behavior", "LifetimeUpdate").unwrap(),
        )
        .unwrap();
        assert_eq!(template.beams.len(), 4);
        assert_eq!(template.beams[0].width.to_bits(), 10.0_f32.to_bits());
        assert_eq!(template.tiling.to_bits(), (-3.0_f32).to_bits());
        assert_eq!(template.scroll.to_bits(), (-2500.0_f32).to_bits());
        assert_eq!(template.lifetime, [3, 3]);
        assert_eq!(template.particles, ["PaladinPointDefenseLaserFlare", ""]);
    }
}

//! Pinned `W3DScorch`: original terrain marks, atlas and bounded newest-first buffers.
use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};
use generals_assets::{
    content,
    map::{MapObject, MapValue},
    virtual_assets::VirtualAssets,
};
use std::{collections::VecDeque, error::Error};

#[cfg(any(test, local_validation))]
mod inspection;
mod render;
#[cfg(test)]
mod tests;
#[cfg(local_validation)]
pub use inspection::Inspection;
pub use render::update;

// W3DScorch.h MAX_SCORCH_MARKS.
const MAX_SCORCH_MARKS: usize = 500;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Mark {
    pub position: [f32; 3],
    pub radius: f32,
    pub kind: i32,
}

struct Marks {
    entries: VecDeque<Mark>,
    deduplicate: bool,
    dirty: bool,
    index_count: usize,
}

impl Marks {
    const fn new(deduplicate: bool) -> Self {
        Self {
            entries: VecDeque::new(),
            deduplicate,
            dirty: true,
            index_count: 0,
        }
    }

    fn add(&mut self, position: [f32; 3], radius: f32, kind: i32) {
        let kind = if (0..9).contains(&kind) { kind } else { 0 };
        let limit = radius / 4.0;
        if self.deduplicate
            && self.entries.iter().any(|mark| {
                mark.kind == kind
                    && (position[0] - mark.position[0]).abs() < limit
                    && (position[1] - mark.position[1]).abs() < limit
                    && (radius - mark.radius).abs() < limit
            })
        {
            return;
        }
        if self.entries.len() >= MAX_SCORCH_MARKS {
            self.entries.pop_front();
        }
        self.entries.push_back(Mark {
            position,
            radius,
            kind,
        });
        self.dirty = true;
    }
}

pub struct Scorches {
    marks: Marks,
    placed: Marks,
    image: Option<Image>,
    texture: Option<Handle<Image>>,
    color: [f32; 4],
}

impl Scorches {
    pub(crate) const fn new(image: Option<Image>) -> Self {
        Self {
            marks: Marks::new(true),
            placed: Marks::new(false),
            image,
            texture: None,
            color: [1.0; 4],
        }
    }

    pub(crate) fn saved(&self) -> VecDeque<Mark> {
        self.marks.entries.clone()
    }

    pub(crate) fn validate_saved(marks: &VecDeque<Mark>) -> bool {
        marks.len() <= MAX_SCORCH_MARKS
            && marks.iter().all(|mark| {
                (0..9).contains(&mark.kind)
                    && mark.radius.is_finite()
                    && mark.position.iter().all(|axis| axis.is_finite())
            })
    }

    pub(crate) fn restore_saved(&mut self, marks: VecDeque<Mark>) {
        self.marks.entries = marks;
        self.marks.dirty = true;
    }

    pub(crate) fn load(assets: &VirtualAssets) -> Result<Self, Box<dyn Error>> {
        let file = content::scan(assets.read("data/ini/gamedata.ini")?)?;
        let files = [file];
        let lines = &crate::skirmish_data::definition(&files, "GameData", "")?.lines;
        let enabled = |name| -> Result<bool, Box<dyn Error>> {
            match crate::skirmish_data::field(lines, 0, name)
                .map(crate::skirmish_data::scalar)
                .transpose()?
            {
                Some("Yes" | "YES") => Ok(true),
                Some("No" | "NO") | None => Ok(false),
                _ => Err("invalid terrain texture filtering flag".into()),
            }
        };
        let trilinear = enabled("TrilinearTerrainTex")?;
        let linear = enabled("BilinearTerrainTex")? || trilinear;
        let mut image = crate::source_texture::load(assets, "EXScorch01.tga")?;
        image.texture_descriptor.format = image.texture_descriptor.format.remove_srgb_suffix();
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            min_filter: if linear {
                ImageFilterMode::Linear
            } else {
                ImageFilterMode::Nearest
            },
            mag_filter: if linear {
                ImageFilterMode::Linear
            } else {
                ImageFilterMode::Nearest
            },
            mipmap_filter: if trilinear {
                ImageFilterMode::Linear
            } else {
                ImageFilterMode::Nearest
            },
            ..default()
        });
        Ok(Self::new(Some(image)))
    }

    pub(crate) fn load_placed(&mut self, objects: &[MapObject]) -> Result<(), Box<dyn Error>> {
        let mut placed = Marks::new(false);
        for object in objects {
            // Native MapObject::isScorch tests the typed scorchType property.
            let Some(kind) = object.scorch_type() else {
                continue;
            };
            let radius = match object.properties.get("objectRadius") {
                Some(MapValue::Real(radius)) if radius.is_finite() => *radius,
                None => 0.0,
                _ => return Err("scorch objectRadius must be a finite real".into()),
            };
            // W3DTerrainVisual passes raw map XYZ; ordinary object Z offsets do not apply.
            placed.add(object.position, radius, kind);
        }
        self.placed = placed;
        Ok(())
    }

    pub(crate) fn add(&mut self, position: [f32; 3], radius: f32, kind: i32) {
        self.marks.add(position, radius, kind);
    }

    #[cfg(any(test, local_validation))]
    pub(crate) fn marks(&self) -> std::collections::vec_deque::Iter<'_, Mark> {
        self.marks.entries.iter()
    }

    pub(crate) fn clear(&mut self) {
        self.marks.entries.clear();
        self.marks.dirty = true;
    }

    pub(crate) const fn set_color(&mut self, color: [f32; 4]) {
        self.color = color;
        self.marks.dirty = true;
        self.placed.dirty = true;
    }
}

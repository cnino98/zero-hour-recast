//! `FontCharsClass::Store_GDI_Char`'s independent character cell. The portable
//! hinter is checked against the font's own hdmx device widths; its gray outline
//! raster remains a separately measured implementation, not Windows GDI pixels.
use super::{Metrics, coverage::native_pixel};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    text::{FontAtlas, FontSmoothing, GlyphAtlasInfo, GlyphCacheKey, get_glyph_atlas_info},
};
use num_traits::ToPrimitive;
use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen, Target},
};
use std::collections::BTreeMap;

pub(super) type Key = (u64, u32, u32, u32);
#[derive(Resource, Default)]
pub(super) struct Cache(BTreeMap<Key, Face>);

#[derive(Clone)]
pub(super) struct Glyph {
    pub atlas: GlyphAtlasInfo,
    pub advance: f32,
    pub height: f32,
    pub overlap: f32,
}
struct Face {
    hints: HintingInstance,
    metrics: Metrics,
    atlases: Vec<FontAtlas>,
    glyphs: BTreeMap<char, Glyph>,
}
impl Cache {
    pub(super) fn glyph(
        &mut self,
        key: Key,
        bytes: &[u8],
        character: char,
        images: &mut Assets<Image>,
    ) -> Result<Glyph, String> {
        let font = FontRef::from_index(bytes, key.1).map_err(|error| error.to_string())?;
        let pixels = f32::from_bits(key.2);
        let scale = f32::from_bits(key.3);
        if let std::collections::btree_map::Entry::Vacant(entry) = self.0.entry(key) {
            let outlines = font.outline_glyphs();
            let hints = HintingInstance::new(
                &outlines,
                Size::new(pixels),
                LocationRef::default(),
                HintingOptions {
                    engine: Engine::Interpreter,
                    // GDI ANTIALIASED_QUALITY samples the bi-level grid-fitted
                    // outlines; its advance widths match bi-level rendering.
                    // Smooth target enables ClearType backward compatibility,
                    // which disables hdmx and changes widths before rasterization.
                    target: Target::Mono,
                },
            )
            .map_err(|error| error.to_string())?;
            entry.insert(Face {
                hints,
                metrics: Metrics::from_data(bytes, key.1).map_err(|error| error.to_string())?,
                atlases: Vec::new(),
                glyphs: BTreeMap::new(),
            });
        }
        let face = self.0.get_mut(&key).expect("inserted font face");
        if let Some(glyph) = face.glyphs.get(&character) {
            return Ok(glyph.clone());
        }
        let id = font
            .charmap()
            .map(character)
            .unwrap_or(skrifa::GlyphId::NOTDEF);
        let mut pen = Pen {
            commands: Vec::new(),
            scale,
            baseline: face.metrics.baseline(pixels),
            origin: if character == 'W' { 1.0 } else { 0.0 },
        };
        let metrics = font
            .outline_glyphs()
            .get(id)
            .ok_or("Source font glyph outline is missing")?
            .draw(DrawSettings::hinted(&face.hints, true), &mut pen)
            .map_err(|error| error.to_string())?;
        let advance = metrics
            .advance_width
            .ok_or("Source font has no hinted character advance")?;
        let advance = (advance * scale).round() + pen.origin;
        let overlap = super::extra_overlap(pixels);
        let height = face.metrics.cell_height(pixels);
        let width = (advance + overlap)
            .max(1.0)
            .to_u32()
            .ok_or("Invalid native font cell width")?;
        let rows = height
            .to_u32()
            .filter(|rows| *rows > 0)
            .ok_or("Invalid native font cell height")?;
        let (mask, _) = zeno::Mask::new(&pen.commands).size(width, rows).render();
        let image = Image::new(
            Extent3d {
                width,
                height: rows,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            mask.into_iter().flat_map(native_pixel).collect(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD,
        );
        let glyph_key = GlyphCacheKey {
            glyph_id: u16::try_from(id.to_u32()).map_err(|error| error.to_string())?,
        };
        let atlas = insert(&mut face.atlases, images, glyph_key, &image)?;
        let glyph = Glyph {
            atlas,
            advance,
            height,
            overlap,
        };
        face.glyphs.insert(character, glyph.clone());
        Ok(glyph)
    }
}

fn insert(
    atlases: &mut Vec<FontAtlas>,
    images: &mut Assets<Image>,
    key: GlyphCacheKey,
    image: &Image,
) -> Result<GlyphAtlasInfo, String> {
    // Render2DSentence allocates 256-pixel texture pages. Larger single cells
    // need a larger page; atlas allocation never changes cell pixels or metrics.
    for atlas in atlases.iter_mut() {
        if atlas
            .add_glyph(images, key, image, Vec2::ZERO, true)
            .is_ok()
        {
            return get_glyph_atlas_info(std::slice::from_mut(atlas), key)
                .ok_or_else(|| "Inserted glyph has no atlas record".into());
        }
    }
    let edge = 256_u32.max((image.width().max(image.height()) + 4).next_power_of_two());
    let mut atlas = FontAtlas::new(images, UVec2::splat(edge), FontSmoothing::AntiAliased);
    atlas
        .add_glyph(images, key, image, Vec2::ZERO, true)
        .map_err(|error| error.to_string())?;
    atlases.push(atlas);
    get_glyph_atlas_info(atlases, key).ok_or_else(|| "Inserted glyph has no atlas record".into())
}

struct Pen {
    commands: Vec<zeno::Command>,
    scale: f32,
    baseline: f32,
    origin: f32,
}
impl Pen {
    fn point(&self, x: f32, y: f32) -> zeno::Point {
        // Keep the authored outline scale rounded before the cell origin addition.
        let scaled_x = x * self.scale;
        [scaled_x + self.origin, self.baseline - y].into()
    }
}
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(zeno::Command::MoveTo(self.point(x, y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(zeno::Command::LineTo(self.point(x, y)));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.commands
            .push(zeno::Command::QuadTo(self.point(cx, cy), self.point(x, y)));
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::CurveTo(
            self.point(ax, ay),
            self.point(bx, by),
            self.point(x, y),
        ));
    }
    fn close(&mut self) {
        self.commands.push(zeno::Command::Close);
    }
}

//! Measure and submit the same native character cells at the real UI boundary.
use super::{NativeFont, raster::Cache, sentence::Sentence};
use crate::{
    control_bar::{UiData, font_data::WindowFont},
    playtest_ui::static_text,
};
use bevy::{
    prelude::*,
    text::{
        ComputedTextBlock, FontCx, LayoutCx, LetterSpacing, LineHeight, TextLayoutInfo,
        TextPipeline,
    },
    ui::{ContentSize, NodeMeasure, UiSystems},
    window::PrimaryWindow,
};

pub fn configure(app: &mut App) {
    app.init_resource::<Cache>();
    app.add_systems(
        PostUpdate,
        (
            admit.after(static_text::prepare).before(UiSystems::Prepare),
            measure
                .after(bevy::ui::widget::measure_text_system)
                .before(UiSystems::Layout),
            draw.after(bevy::ui::widget::text_system)
                .before(static_text::align),
        ),
    );
}

pub fn measure_file_rows(
    world: &mut World,
    data: &UiData,
    source: &WindowFont,
    render: Vec2,
    rows: impl Iterator<Item = Vec<(String, f32)>>,
) -> Result<Vec<f32>, String> {
    let (handle, pixels) = data.window_fonts.presentation(source, render, 1.0);
    let font = world
        .resource::<Assets<Font>>()
        .get(&handle)
        .cloned()
        .ok_or("File list font is unavailable")?;
    let scale = data.window_fonts.horizontal_scale(source, render);
    let line_height = super::Metrics::read(&font)
        .map_err(|error| error.to_string())?
        .cell_height(pixels);
    let style = TextFont {
        font: handle.into(),
        font_size: FontSize::Px(pixels),
        font_features: super::native_features(),
        ..default()
    };
    world.resource_scope(|world, mut cache: Mut<Cache>| {
        rows.map(|columns| {
            let mut height = 0.0_f32;
            for (value, width) in columns {
                let computed = shape_file_text(world, &style, line_height, render, &value)?;
                height = height.max(Sentence::wrapped_height(
                    &computed,
                    &value,
                    scale,
                    width,
                    data.window_fonts.hard_wrap,
                    &mut cache,
                    &mut world.resource_mut::<Assets<Image>>(),
                )?);
            }
            Ok(height + 1.0)
        })
        .collect()
    })
}
fn shape_file_text(
    world: &mut World,
    style: &TextFont,
    height: f32,
    render: Vec2,
    text: &str,
) -> Result<ComputedTextBlock, String> {
    world.resource_scope(|world, mut fonts: Mut<FontCx>| {
        world.resource_scope(|world, mut layouts: Mut<LayoutCx>| {
            let mut computed = ComputedTextBlock::default();
            TextPipeline::default()
                .create_text_measure(
                    Entity::PLACEHOLDER,
                    world.resource::<Assets<Font>>(),
                    std::iter::once((
                        Entity::PLACEHOLDER,
                        0,
                        text,
                        style,
                        Color::WHITE,
                        LineHeight::Px(height),
                        LetterSpacing::default(),
                    )),
                    1.0,
                    &TextLayout::no_wrap(),
                    &mut computed,
                    &mut fonts,
                    &mut layouts,
                    render,
                    16.0,
                )
                .map_err(|error| error.to_string())?;
            Ok(computed)
        })
    })
}

type UnpreparedText = (With<WindowFont>, Without<NativeFont>, With<Text>);

fn admit(mut commands: Commands, labels: Query<Entity, UnpreparedText>) {
    for entity in &labels {
        commands.entity(entity).insert(NativeFont);
    }
}

type SourceText<'w, 's> = Query<'w, 's, (Option<&'static Text>, Option<&'static TextSpan>)>;
fn content(computed: &ComputedTextBlock, texts: &SourceText) -> String {
    computed
        .entities()
        .iter()
        .filter_map(|section| texts.get(section.entity).ok())
        .map(|(root, span)| {
            root.map_or_else(
                || span.map_or("", |span| span.0.as_str()),
                |root| root.0.as_str(),
            )
        })
        .collect()
}
#[derive(bevy::ecs::system::SystemParam)]
struct RasterResources<'w> {
    cache: ResMut<'w, Cache>,
    images: ResMut<'w, Assets<Image>>,
}
type MeasuredText<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, ComputedTextBlock>,
        Ref<'static, TextLayout>,
        Option<&'static WindowFont>,
        &'static mut ContentSize,
        Option<&'static Sentence>,
    ),
    With<NativeFont>,
>;
fn measure(
    mut commands: Commands,
    data: Res<UiData>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut resources: RasterResources,
    texts: SourceText,
    mut labels: MeasuredText,
) {
    let data = data.into_inner();
    let window = window.into_inner();
    for (entity, computed, layout, source, mut size, previous) in &mut labels {
        if previous.is_some() && !computed.is_changed() && !layout.is_changed() {
            continue;
        }
        let scale = source.map_or(1.0, |source| {
            data.window_fonts
                .horizontal_scale(source, window.physical_size().as_vec2())
        });
        let mut sentence = match Sentence::shape(
            &computed,
            &content(&computed, &texts),
            scale,
            &mut resources.cache,
            &mut resources.images,
        ) {
            Ok(sentence) => sentence,
            Err(error) => {
                error!("Original font raster: {error}");
                continue;
            }
        };
        sentence.wrap = layout.linebreak != bevy::text::LineBreak::NoWrap;
        sentence.hard = data.window_fonts.hard_wrap;
        sentence.centered = source.is_some_and(|source| source.static_wrap_centered);
        size.set(NodeMeasure::Custom(Box::new(sentence.clone())));
        commands.entity(entity).insert(sentence);
    }
}
type DrawText<'w, 's> = Query<
    'w,
    's,
    (
        &'static Sentence,
        &'static ComputedNode,
        &'static TextLayout,
        Option<&'static WindowFont>,
        &'static mut TextLayoutInfo,
    ),
    With<NativeFont>,
>;
fn draw(mut labels: DrawText) {
    for (sentence, node, layout, source, mut output) in &mut labels {
        let justify = if source.is_some_and(|source| source.static_centered.is_some()) {
            Justify::Left
        } else {
            layout.justify
        };
        sentence.draw(
            Some(node.size().x),
            justify,
            node.inverse_scale_factor(),
            &mut output,
        );
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/fonts/layout.rs"
    ));
}

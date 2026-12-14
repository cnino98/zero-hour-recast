//! `ControlBarPopupDescription` and `W3DStaticText` use render-pixel margins.
use super::{Cell, Content, Hotkey, Label, Panel, Part, TitleSpan};
use crate::{control_bar::UiData, playtest_ui::window_geometry::render_rect};
use bevy::{prelude::*, text::TextLayoutInfo, window::PrimaryWindow};

// Native popup floor and W3DStaticText's unscaled display-pixel insets.
const MINIMUM_HEIGHT: f32 = 102.0;
const WRAP_MARGIN: f32 = 10.0;
const LEFT_MARGIN: f32 = 7.0;

type Panels<'w, 's> = Query<'w, 's, &'static mut Node, (With<Panel>, Without<Cell>)>;
type Cells<'w, 's> = Query<'w, 's, (&'static Cell, &'static mut Node), Without<Panel>>;
type Labels<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static Label>,
        Has<Hotkey>,
        &'static mut Text,
        &'static mut TextColor,
        Option<&'static mut TextShadow>,
    ),
    Or<(With<Label>, With<Hotkey>)>,
>;

pub fn prepare(
    window: Single<&Window, With<PrimaryWindow>>,
    data: Res<UiData>,
    content: Option<Res<Content>>,
    mut panels: Panels,
    mut cells: Cells,
    mut labels: Labels,
    mut spans: Query<(&TitleSpan, &mut TextSpan)>,
) {
    let Some(content) = content else { return };
    let data = data.into_inner();
    let window = window.into_inner();
    let render = window.physical_size().as_vec2();
    let scale = window.scale_factor().recip();
    if content.is_empty() {
        for mut node in &mut panels {
            node.reborrow()
                .map_unchanged(|node| &mut node.display)
                .set_if_neq(Display::None);
        }
        if content.is_changed() {
            update_text(&content, data, scale, &mut labels, &mut spans);
        }
        return;
    }
    let parent = render_rect(
        data.windows["ControlBarPopupDescription.wnd:Parent"],
        render,
    );
    let description = render_rect(data.windows[Part::Description.window()], render);
    for mut node in &mut panels {
        let mut next = node.clone();
        next.display = Display::Flex;
        next.left = px(parent.min.x * scale);
        next.bottom = px((render.y - parent.max.y) * scale);
        next.width = px(parent.width() * scale);
        next.min_height = px(MINIMUM_HEIGHT * scale);
        next.padding.bottom = px((parent.max.y - description.max.y) * scale);
        node.set_if_neq(next);
    }
    for (cell, mut node) in &mut cells {
        let bounds = render_rect(data.windows[cell.0.window()], render);
        let mut next = node.clone();
        next.left = px((bounds.min.x - parent.min.x) * scale);
        next.width = px(bounds.width() * scale);
        next.padding.right = px(WRAP_MARGIN * scale);
        if cell.0 == Part::Description {
            next.height = Val::Auto;
            next.flex_grow = 1.0;
        } else {
            next.height = px(bounds.height() * scale);
        }
        node.set_if_neq(next);
    }
    update_text(&content, data, scale, &mut labels, &mut spans);
}

fn update_text(
    content: &Content,
    data: &UiData,
    scale: f32,
    labels: &mut Labels,
    spans: &mut Query<(&TitleSpan, &mut TextSpan)>,
) {
    let (prefix, marked, suffix) = content.title_parts();
    for (label, hotkey, mut text, mut color, shadow) in labels {
        let value = match label.map(|label| label.0) {
            Some(Part::Name) => prefix,
            Some(Part::Cost) => &content.cost,
            Some(Part::Description) => &content.description,
            None if hotkey => marked,
            None => continue,
        };
        if text.0 != value {
            text.0.clear();
            text.0.push_str(value);
        }
        if hotkey {
            color.set_if_neq(TextColor(data.hotkey_color));
        }
        if let Some(mut shadow) = shadow {
            shadow
                .reborrow()
                .map_unchanged(|shadow| &mut shadow.offset)
                .set_if_neq(Vec2::splat(scale));
        }
    }
    for (span, mut text) in spans {
        let value = if span.0 { marked } else { suffix };
        if text.0 != value {
            text.0.clear();
            text.0.push_str(value);
        }
    }
}

type AlignedLabels<'w, 's> = Query<
    'w,
    's,
    (
        &'static Label,
        &'static TextFont,
        &'static crate::control_bar::font_data::WindowFont,
        &'static ChildOf,
        &'static ComputedNode,
        &'static mut TextLayoutInfo,
        &'static mut UiGlobalTransform,
    ),
    (Without<Cell>, Without<Hotkey>),
>;
type Hotkeys<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static TextLayoutInfo,
        &'static mut UiGlobalTransform,
    ),
    (With<Hotkey>, Without<Cell>, Without<Label>),
>;

pub fn align(
    content: Option<Res<Content>>,
    cells: Query<(&ComputedNode, &UiGlobalTransform), With<Cell>>,
    mut labels: AlignedLabels,
    mut hotkeys: Hotkeys,
) {
    let marked = content
        .map(Res::into_inner)
        .map_or("", |content| content.title_parts().1);
    let mut marked_origin = None;
    for (label, font, source, parent, node, mut text, mut transform) in &mut labels {
        let Ok((cell, cell_transform)) = cells.get(parent.parent()) else {
            continue;
        };
        let bounds = Rect::from_center_size(cell_transform.translation, cell.size());
        let text_size = text.size / node.inverse_scale_factor();
        let origin = Vec2::new(
            bounds.min.x
                + if label.0 == Part::Name {
                    (bounds.width() / 2.0).floor() - (text_size.x / 2.0).floor()
                } else {
                    LEFT_MARGIN
                },
            bounds.min.y + (bounds.height() / 2.0).floor() - (text_size.y / 2.0).floor(),
        );
        let mut affine = **cell_transform;
        affine.translation = origin + node.size() * 0.5;
        transform.set_if_neq(affine.into());
        if label.0 == Part::Name
            && let Some(glyph) = text.glyphs.iter().find(|glyph| glyph.section_index == 1)
        {
            // Preserve the regular-font advance; the source draws the marked
            // character separately in bold without changing the title width.
            let baseline =
                glyph.position - glyph.atlas_info.rect.size() * 0.5 - glyph.atlas_info.offset;
            marked_origin = Some(origin + baseline);
            let line = glyph.line_index;
            if source.static_wrap_centered
                && let FontSize::Px(pixels) = font.font_size
            {
                // Build_Sentence_Centered adds drawing-only overlap after the
                // marked cell (+1 for uppercase M). The noncentered path does
                // not; neither path adds it to formatted measurement extents.
                let extra =
                    crate::render::fonts::extra_overlap(pixels / node.inverse_scale_factor())
                        + f32::from(u8::from(marked == "M"));
                for suffix in &mut text.glyphs {
                    if suffix.section_index > 1 && suffix.line_index == line {
                        suffix.position.x += extra;
                    }
                }
            }
            text.glyphs.retain(|glyph| glyph.section_index != 1);
        }
    }
    for (node, text, mut transform) in &mut hotkeys {
        if let (Some(origin), Some(glyph)) = (marked_origin, text.glyphs.first()) {
            let baseline =
                glyph.position - glyph.atlas_info.rect.size() * 0.5 - glyph.atlas_info.offset;
            let mut affine = **transform;
            affine.translation = origin - baseline + node.size() * 0.5;
            transform.set_if_neq(affine.into());
        }
    }
}

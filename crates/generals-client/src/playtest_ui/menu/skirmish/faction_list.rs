//! `ComboBox` MAXDISPLAY viewport and native fixed-pixel list scrollbar.
use super::{Action, Dropdown, Layer, Menu, UiData};
use crate::playtest_ui::{
    NativeList, ReleaseButton, UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH, at, release_input,
};
use bevy::{
    ecs::{message::MessageCursor, system::SystemParam},
    input::mouse::MouseWheel,
    prelude::*,
    text::TextLayoutInfo,
    ui::FocusPolicy,
    window::PrimaryWindow,
};

// GadgetComboBoxInput and GadgetListboxCreateScrollbar, physical creation pixels.
// computeTotalHeight adds one physical pixel per text row. Combo viewport adds two.
const ROW_SPACING: f32 = 1.0;
const VIEWPORT_ROW_SPACING: f32 = 2.0;
const LIST_BORDER: f32 = 2.0;
const FRAME_WIDTH: f32 = 1.0;
const SCROLL_WIDTH: f32 = 21.0;
const SCROLL_HEIGHT: f32 = 22.0;
// Opening the combo resizes its list/slider. GadgetVerticalSlider::GGM_RESIZED
// replaces the creation-time thumb height with GADGET_SIZE, before display.
const THUMB_HEIGHT: f32 = 16.0;
const TRACK_GAP: f32 = 1.0;
// GadgetSliderInput moves the thumb by one fifth of the track on a track click.
const TRACK_PAGE_DIVISOR: f32 = 5.0;

#[derive(Component)]
struct List {
    slot: usize,
    area: Rect,
    count: usize,
    visible: usize,
    first: usize,
    drag: Option<f32>,
}

#[derive(Component)]
struct Row {
    list: Entity,
    index: usize,
}

#[derive(Component, Clone, Copy)]
enum Part {
    Up,
    Down,
    Track,
    Thumb,
}

#[derive(Component)]
struct ScrollPart {
    list: Entity,
    part: Part,
}

pub(super) fn spawn(
    commands: &mut Commands,
    data: &UiData,
    slot: usize,
    area: Rect,
    items: Vec<(Action, &str)>,
) {
    let visible = data.faction_max_display[&slot].min(items.len());
    // Text must be shaped before its measured physical height can size the viewport.
    let bounds = Rect::new(area.min.x, area.max.y, area.max.x, area.max.y);
    let list = commands
        .spawn((
            List {
                slot,
                area: bounds,
                count: items.len(),
                visible,
                first: 0,
                drag: None,
            },
            NativeList(Dropdown::Faction(slot)),
            Layer::Dropdown(Dropdown::Faction(slot)),
            FocusPolicy::Block,
            at(bounds),
            BackgroundColor(Color::BLACK),
            BorderColor::all(Color::srgb_u8(49, 55, 168)),
            ZIndex(44),
        ))
        .id();
    let count = items.len();
    for (index, (action, label)) in items.into_iter().enumerate() {
        let row = super::row(
            commands,
            data,
            (Dropdown::Faction(slot), index),
            bounds,
            action,
            label,
        );
        commands.entity(row).insert(Row { list, index });
        if index >= visible {
            commands.entity(row).insert(Node {
                display: Display::None,
                ..default()
            });
        }
    }
    if count > visible {
        for part in [Part::Up, Part::Down, Part::Track, Part::Thumb] {
            let image = match part {
                Part::Up => "VSliderUpButtonEnabled",
                Part::Down => "VSliderDownButtonEnabled",
                Part::Thumb => "ScrollBarThumbEnabled",
                Part::Track => "BlackSquare",
            };
            commands.spawn((
                ScrollPart { list, part },
                Button,
                ReleaseButton { armed: false },
                FocusPolicy::Block,
                Layer::Dropdown(Dropdown::Faction(slot)),
                part_image(part, data.image(image)),
                Node::default(),
                ZIndex(if matches!(part, Part::Thumb) { 47 } else { 46 }),
            ));
        }
    }
}

fn number(value: usize) -> f32 {
    f32::from(u16::try_from(value).expect("source faction list capacity"))
}

const fn part_image(part: Part, mut image: ImageNode) -> ImageNode {
    // Installed thumb images are 21x22; the resized native quad is 21x16.
    if matches!(part, Part::Thumb) {
        image.image_mode = NodeImageMode::Stretch;
    }
    image
}

fn row_area(area: Rect, index: usize, first: usize, row_height: f32, gutter: f32) -> Rect {
    // Keep the native separate multiply/add rounding order.
    let offset = number(index.saturating_sub(first)) * row_height;
    let top = area.min.y + LIST_BORDER + offset;
    Rect::new(
        area.min.x + LIST_BORDER,
        top,
        area.max.x - LIST_BORDER - gutter,
        top + row_height,
    )
}

// GadgetListboxCreateScrollbar: 21x22 source creation pixels, 2px edge,
// 3px track gap. These remain physical pixels when the authored WND is scaled.
fn scroll_rects(area: Rect, first: usize, maximum: usize) -> [Rect; 4] {
    let x = area.max.x - SCROLL_WIDTH - LIST_BORDER;
    let up = Rect::new(
        x,
        area.min.y + LIST_BORDER,
        x + SCROLL_WIDTH,
        area.min.y + LIST_BORDER + SCROLL_HEIGHT,
    );
    let down = Rect::new(
        x,
        area.max.y - LIST_BORDER - SCROLL_HEIGHT,
        x + SCROLL_WIDTH,
        area.max.y - LIST_BORDER,
    );
    let track = Rect::new(
        x,
        up.max.y + TRACK_GAP,
        x + SCROLL_WIDTH,
        down.min.y - TRACK_GAP,
    );
    let travel = (track.height() - THUMB_HEIGHT).max(0.0);
    let offset = if maximum == 0 {
        0.0
    } else {
        (travel * number(first) / number(maximum)).trunc()
    };
    let thumb = Rect::new(
        x,
        track.min.y + offset,
        x + SCROLL_WIDTH,
        track.min.y + offset + THUMB_HEIGHT,
    );
    [up, down, track, thumb]
}

type ListView<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut List, &'static mut Node),
    (
        Without<Row>,
        Without<ScrollPart>,
        Without<super::controls::ColorRow>,
        Without<super::controls::ColorList>,
    ),
>;
type RowView<'w, 's> = Query<
    'w,
    's,
    (&'static Row, &'static Children, &'static mut Node),
    (
        Without<ScrollPart>,
        Without<super::controls::ColorRow>,
        Without<super::controls::ColorList>,
    ),
>;
type PartView<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ScrollPart,
        &'static ReleaseButton,
        &'static Interaction,
        &'static mut Node,
        &'static mut ImageNode,
    ),
    (
        Without<Row>,
        Without<super::controls::ColorRow>,
        Without<super::controls::ColorList>,
    ),
>;

#[derive(SystemParam)]
pub struct Lists<'w, 's> {
    window: Query<'w, 's, (Entity, &'static Window), With<PrimaryWindow>>,
    panels: ListView<'w, 's>,
    labels: Query<'w, 's, (&'static TextLayoutInfo, &'static ComputedNode)>,
    rows: RowView<'w, 's>,
    parts: PartView<'w, 's>,
    wheel: Option<Res<'w, Messages<MouseWheel>>>,
    cursor: Local<'s, MessageCursor<MouseWheel>>,
    releases: Option<ResMut<'w, release_input::Releases>>,
    data: Option<Res<'w, UiData>>,
    keyboard: Option<Res<'w, super::super::keyboard::Selection>>,
}

impl Lists<'_, '_> {
    pub(super) fn update(&mut self, menu: &Menu, buttons: &ButtonInput<MouseButton>) {
        let Ok((window_entity, window)) = self.window.single() else {
            return;
        };
        let scale = window.physical_size().as_vec2() / Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT);
        let cursor = window.physical_cursor_position();
        let wheel: Vec<_> = self
            .wheel
            .as_deref()
            .map(|events| self.cursor.read(events).copied().collect())
            .unwrap_or_default();
        let parts = &self.parts;
        let clicks = self
            .releases
            .as_deref_mut()
            .map(|releases| releases.take_clicks_for(|entity| parts.get(entity).is_ok()))
            .unwrap_or_default();
        for (entity, mut list, mut panel) in &mut self.panels {
            let height = measured_line_height(&self.rows, &self.labels, entity);
            if height <= 0.0 {
                continue;
            }
            let row_height = height + ROW_SPACING;
            let physical = panel_area(&list, scale, height + VIEWPORT_ROW_SPACING);
            *panel = Node {
                border: UiRect::all(px(FRAME_WIDTH / window.scale_factor())),
                ..at(Rect::from_corners(
                    physical.min / scale,
                    physical.max / scale,
                ))
            };
            let maximum = list.count - list.visible;
            if menu.open == Some(Dropdown::Faction(list.slot)) {
                if let Some(keyboard) = self
                    .keyboard
                    .as_ref()
                    .filter(|keyboard| keyboard.is_changed())
                    && let Some((Dropdown::Faction(slot), index, top)) = keyboard.reveal
                    && slot == list.slot
                {
                    if top || index < list.first {
                        list.first = index.min(maximum);
                    }
                    if index >= list.first + list.visible {
                        list.first = (index + 1 - list.visible).min(maximum);
                    }
                }
                wheel_scroll(&mut list, &wheel, window_entity, cursor, physical);
                if let Some(point) = cursor.filter(|_| maximum > 0) {
                    let [_, _, track, thumb] = scroll_rects(physical, list.first, maximum);
                    for &clicked in &clicks {
                        let Ok((_, part, ..)) = self.parts.get(clicked) else {
                            continue;
                        };
                        if part.list != entity {
                            continue;
                        }
                        clicked_scroll(&mut list, part.part, point, track, thumb, maximum);
                    }
                    for (part_entity, part, release, ..) in &self.parts {
                        if part.list != entity || !matches!(part.part, Part::Thumb) {
                            continue;
                        }
                        if self
                            .releases
                            .as_deref()
                            .is_some_and(|input| input.pressed(part_entity))
                            && release.armed
                        {
                            list.drag = Some(point.y - thumb.min.y);
                        }
                        if !release.armed {
                            list.drag = None;
                        }
                    }
                    if buttons.pressed(MouseButton::Left)
                        && let Some(offset) = list.drag
                    {
                        list.first = scroll_position(track, point.y - offset, maximum);
                    }
                }
            } else {
                list.drag = None;
            }
            if !buttons.pressed(MouseButton::Left) {
                list.drag = None;
            }
            layout_rows(&mut self.rows, entity, &list, physical, row_height, scale);
            layout_parts(
                &mut self.parts,
                self.data.as_deref(),
                entity,
                &list,
                physical,
                scale,
            );
        }
    }
}

fn scroll_position(track: Rect, top: f32, maximum: usize) -> usize {
    let travel = track.height() - THUMB_HEIGHT;
    if travel <= 0.0 {
        return 0;
    }
    let ratio = ((top - track.min.y) / travel).clamp(0.0, 1.0);
    num_traits::ToPrimitive::to_usize(&(ratio * number(maximum)).trunc())
        .expect("bounded scroll position")
}

#[cfg(test)]
mod tests;

fn clicked_scroll(
    list: &mut List,
    part: Part,
    point: Vec2,
    track: Rect,
    thumb: Rect,
    maximum: usize,
) {
    match part {
        Part::Up => list.first = list.first.saturating_sub(1),
        Part::Down => list.first = (list.first + 1).min(maximum),
        Part::Track => {
            let centre = thumb.center().y;
            let change = (track.height() / TRACK_PAGE_DIVISOR).trunc();
            let centre = if point.y >= centre {
                (centre + change).min(point.y)
            } else {
                (centre - change).max(point.y)
            };
            list.first = scroll_position(track, centre - THUMB_HEIGHT / 2.0, maximum);
        }
        Part::Thumb => {}
    }
}

fn layout_rows(
    rows: &mut RowView<'_, '_>,
    entity: Entity,
    list: &List,
    physical: Rect,
    row_height: f32,
    scale: Vec2,
) {
    let maximum = list.count - list.visible;
    for (row, _, mut node) in rows {
        if row.list != entity {
            continue;
        }
        if (list.first..list.first + list.visible).contains(&row.index) {
            let row = row_area(
                physical,
                row.index,
                list.first,
                row_height,
                if maximum > 0 {
                    SCROLL_WIDTH + LIST_BORDER
                } else {
                    0.0
                },
            );
            *node = at(Rect::from_corners(row.min / scale, row.max / scale));
        } else {
            node.display = Display::None;
        }
    }
}

fn layout_parts(
    parts: &mut PartView<'_, '_>,
    data: Option<&UiData>,
    entity: Entity,
    list: &List,
    physical: Rect,
    scale: Vec2,
) {
    let maximum = list.count - list.visible;
    let rects = scroll_rects(physical, list.first, maximum);
    for (_, part, _, interaction, mut node, mut image) in parts {
        if part.list != entity {
            continue;
        }
        let index = match part.part {
            Part::Up => 0,
            Part::Down => 1,
            Part::Track => 2,
            Part::Thumb => 3,
        };
        let rect = rects[index];
        *node = at(Rect::from_corners(rect.min / scale, rect.max / scale));
        if let Some(data) = data {
            let state = match interaction {
                Interaction::None => "Enabled",
                Interaction::Hovered => "Hilite",
                Interaction::Pressed => "HiliteSelected",
            };
            let name = match part.part {
                Part::Up => "VSliderUpButton",
                Part::Down => "VSliderDownButton",
                Part::Thumb => "ScrollBarThumb",
                Part::Track => continue,
            };
            crate::playtest_ui::set_image(
                &mut image,
                part_image(part.part, data.image(&format!("{name}{state}"))),
            );
        }
    }
}

fn measured_line_height(
    rows: &RowView<'_, '_>,
    labels: &Query<(&TextLayoutInfo, &ComputedNode)>,
    entity: Entity,
) -> f32 {
    // Keep display and hit geometry tied to the same shaped Bevy physical
    // pixels; GDI/GeneralsX backend rasterization equivalence remains separate.
    rows.iter()
        .filter(|(row, _, node)| row.list == entity && node.display != Display::None)
        .flat_map(|(_, children, _)| children.iter())
        .filter_map(|child| labels.get(child).ok())
        .filter(|(_, geometry)| geometry.inverse_scale_factor() > 0.0)
        .map(|(text, geometry)| text.size.y / geometry.inverse_scale_factor())
        .fold(0.0_f32, f32::max)
}

fn wheel_scroll(
    list: &mut List,
    wheel: &[MouseWheel],
    window_entity: Entity,
    cursor: Option<Vec2>,
    physical: Rect,
) {
    let maximum = list.count - list.visible;
    for event in wheel {
        if event.window == window_entity && cursor.is_some_and(|point| physical.contains(point)) {
            list.first = if event.y > 0.0 {
                list.first.saturating_sub(1)
            } else if event.y < 0.0 {
                (list.first + 1).min(maximum)
            } else {
                list.first
            };
        }
    }
}

fn panel_area(list: &List, scale: Vec2, row_height: f32) -> Rect {
    let min = list.area.min * scale;
    let content_height = number(list.visible) * row_height;
    let rows_bottom = min.y + content_height;
    let border_height = LIST_BORDER * 2.0;
    Rect::new(
        min.x,
        min.y,
        list.area.max.x * scale.x,
        rows_bottom + border_height,
    )
}

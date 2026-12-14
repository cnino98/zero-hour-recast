//! Native career labels and `W3DListBox` battle-honor image cells.
use super::{Layer, UiData, at};
use crate::playtest_ui::window_geometry::{WindowRect, render_rect};
use bevy::{prelude::*, window::PrimaryWindow};

#[derive(Component)]
pub struct Stat(&'static str);
#[derive(Component)]
pub struct Icon(usize);

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    for label in &data.honors.labels {
        let source = &label.window;
        let entity = commands
            .spawn((
                Layer::SkirmishUnderlying,
                Text::new(&source.text),
                crate::playtest_ui::FontPoints(source.font_size),
                data.window_fonts.window(&label.name),
                WindowRect(source.area),
                at(source.area),
                TextColor(source.text_color),
                TextShadow {
                    offset: Vec2::ONE,
                    color: source.text_border,
                },
                TextLayout::justify(if source.wrap_centered {
                    Justify::Center
                } else {
                    Justify::Left
                }),
                ZIndex(34),
            ))
            .id();
        if let Some(field) = label.field {
            commands.entity(entity).insert(Stat(field));
        }
    }
    let parent = commands
        .spawn((
            Layer::SkirmishUnderlying,
            WindowRect(data.honors.list),
            Node {
                overflow: Overflow::clip(),
                ..at(data.honors.list)
            },
            ZIndex(34),
        ))
        .id();
    for index in 0..12 {
        let child = commands
            .spawn((Icon(index), ImageNode::default(), Node::default()))
            .id();
        commands.entity(parent).add_child(child);
        let hint = commands
            .spawn((super::super::tooltips::Honor(index), Node::default()))
            .id();
        commands.entity(parent).add_child(hint);
    }
}

pub fn update(
    data: Res<UiData>,
    maps: Option<Res<crate::content::map_selection::MapSelection>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut labels: Query<(&Stat, &mut Text)>,
    mut icons: Query<(&Icon, &mut ImageNode, &mut Node), Without<super::super::tooltips::Honor>>,
    mut hints: Query<(&super::super::tooltips::Honor, &mut Node), Without<Icon>>,
) {
    let data = data.into_inner();
    let maps = maps.map(Res::into_inner);
    let window = window.into_inner();
    for (field, mut label) in &mut labels {
        let value = data.preferences.records.number(field.0).to_string();
        if label.0 != value {
            label.0 = value;
        }
    }
    let view = window.physical_size().as_vec2();
    let list = render_rect(data.honors.list, view);
    let width = (40.0 * view.x / super::UI_DESIGN_WIDTH).trunc();
    let height = (41.0 * view.y / super::UI_DESIGN_HEIGHT).trunc();
    let columns: Vec<_> = data
        .honors
        .columns
        .iter()
        .map(|width| (list.width() * f32::from(*width) / 100.0).trunc())
        .collect();
    for (hint, mut node) in &mut hints {
        let column = hint.0 % columns.len();
        let row = hint.0 / columns.len();
        let left = columns[..column].iter().sum::<f32>();
        let row_offset =
            f32::from(u16::try_from(row).expect("native honor rows")) * (height + 14.0);
        let top = 4.0 + row_offset;
        *node = Node {
            position_type: PositionType::Absolute,
            left: px(left / window.scale_factor()),
            top: px(top / window.scale_factor()),
            width: px(columns[column] / window.scale_factor()),
            height: px((height + 14.0) / window.scale_factor()),
            ..default()
        };
    }
    let honors = data.preferences.records.honors_view(maps);
    for (index, mut image, mut node) in &mut icons {
        let Some(honor) = honors.get(index.0) else {
            continue;
        };
        let column = index.0 % columns.len();
        let row = index.0 / columns.len();
        let width = width - f32::from(u8::from(column == 0));
        let x = columns[..column].iter().sum::<f32>() + ((columns[column] - width) / 2.0).trunc();
        let row_offset =
            f32::from(u16::try_from(row).expect("native honor rows")) * (height + 14.0);
        let y = 17.0 + row_offset;
        *image = data.image(honor.image);
        image.color = if honor.enabled {
            Color::WHITE
        } else {
            Color::srgb_u8(80, 80, 80)
        };
        *node = Node {
            position_type: PositionType::Absolute,
            left: px(x / window.scale_factor()),
            top: px(y / window.scale_factor()),
            width: px(width / window.scale_factor()),
            height: px(height / window.scale_factor()),
            ..default()
        };
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/menu/skirmish/honors/installed.rs"
    ));
}

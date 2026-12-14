//! `PopupSaveLoad`'s focused text entry uses the common W3D physical-pixel layout.
use super::render::Owned;
use crate::{
    control_bar::library::Item,
    playtest_ui::{
        Layer, Menu, UiData, at,
        menu::{Page, artwork},
        text_entry,
        window_geometry::WindowRect,
    },
};
use bevy::{prelude::*, text::TextLayoutInfo, window::PrimaryWindow};

#[derive(Component)]
pub(super) struct Field {
    clip: Entity,
    label: Entity,
    caret: Entity,
    frame: u8,
    colors: [(Color, Color); 2],
}

pub(super) fn spawn(commands: &mut Commands, data: &UiData, item: &Item, order: i32) -> Entity {
    let area = item.window.area;
    let parent = commands
        .spawn((
            Owned,
            Layer::Library,
            Button,
            crate::playtest_ui::Action::Library(super::Action::DescriptionField),
            WindowRect(area),
            at(area),
            ZIndex(order),
        ))
        .id();
    let caps = Vec2::new(
        data.image_size("TextEntryEnabledLeftEnd").x,
        data.image_size("TextEntryEnabledRightEnd").x,
    );
    for (name, section) in [
        ("LeftEnd", artwork::Section::Left),
        ("RepeatingCenter", artwork::Section::Center),
        ("SmallRepeatingCenter", artwork::Section::Remainder),
        ("RightEnd", artwork::Section::Right),
    ] {
        let states = ["Enabled", "Hilite", "Hilite"].map(|state| format!("TextEntry{state}{name}"));
        artwork::piece(
            commands,
            data,
            parent,
            states,
            artwork::Strip::new(
                parent,
                section,
                caps,
                0.,
                data.image_size("TextEntryEnabledRepeatingCenter").x,
                artwork::Family::TextEntry,
            ),
        );
    }
    let clip = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(1),
            ChildOf(parent),
        ))
        .id();
    let label = commands
        .spawn((
            Text::new(""),
            data.window_fonts.window(&item.name),
            TextFont::default(),
            TextLayout::no_wrap(),
            TextColor(item.window.text_color),
            TextShadow {
                offset: Vec2::ONE,
                color: item.window.text_border,
            },
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            ChildOf(clip),
        ))
        .id();
    let caret = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            BackgroundColor(item.window.text_color),
            Visibility::Hidden,
            ZIndex(2),
            ChildOf(parent),
        ))
        .id();
    let style = item.entry.expect("WND entry appearance");
    commands.entity(parent).insert(Field {
        clip,
        label,
        caret,
        frame: 0,
        colors: [
            (item.window.text_color, item.window.text_border),
            (style.hilite, style.hilite_border),
        ],
    });
    parent
}

pub(super) fn present(
    menu: Res<Menu>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut fields: Query<(&mut Field, &ComputedNode, &UiGlobalTransform, &Interaction)>,
    mut nodes: Query<&mut Node>,
    mut labels: Query<(&mut Text, &TextLayoutInfo, &mut TextShadow, &mut TextColor)>,
    mut carets: Query<(&mut Visibility, &mut BackgroundColor)>,
) {
    let Page::Library(browser) = &menu.into_inner().page else {
        return;
    };
    if !browser.entry_visible() {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    for (mut field, geometry, transform, interaction) in &mut fields {
        let (color, border) = field.colors[usize::from(*interaction != Interaction::None)];
        let Ok((mut label, layout, mut shadow, mut text_color)) = labels.get_mut(field.label)
        else {
            continue;
        };
        let mut displayed = browser.entry.clone();
        text_entry::append_bounded(
            &mut displayed,
            &browser.composition,
            browser.capacity.saturating_sub(1),
        );
        label
            .reborrow()
            .map_unchanged(|text| &mut text.0)
            .set_if_neq(displayed);
        text_color.set_if_neq(TextColor(color));
        shadow.set_if_neq(TextShadow {
            color: border,
            offset: Vec2::splat(geometry.inverse_scale_factor()),
        });
        let Ok([mut text, mut clip, mut caret]) =
            nodes.get_many_mut([field.label, field.clip, field.caret])
        else {
            continue;
        };
        text_entry::position_content(
            (geometry, transform),
            layout.size,
            0.,
            &mut window,
            &mut text,
            &mut clip,
            &mut caret,
        );
        if let Ok((mut visibility, mut background)) = carets.get_mut(field.caret) {
            background.set_if_neq(BackgroundColor(color));
            visibility.set_if_neq(
                if window.focused && browser.entry_focused() && (field.frame >> 3) & 1 != 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            );
        }
        if window.focused {
            field.frame = field.frame.wrapping_add(1);
        }
    }
}

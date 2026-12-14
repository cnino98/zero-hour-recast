//! `CreditsManager` scrolls in whole display pixels and fades in the outer thirds.
use super::{Action, Mode, render::Owned};
use crate::playtest_ui::{Menu, UiData, menu::Page};
use bevy::{prelude::*, window::PrimaryWindow};

#[derive(Component, Default)]
pub(super) struct Playback {
    frame: u32,
    next: usize,
    lines: Vec<Active>,
}
struct Active {
    index: usize,
    y: f32,
    height: f32,
    labels: Vec<Entity>,
}

pub(super) fn advance(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    data: Res<UiData>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut roll: Query<&mut Playback>,
    mut labels: Query<(&mut Node, &mut TextColor, &mut TextShadow)>,
) {
    let Page::Library(browser) = &mut menu.page else {
        return;
    };
    if browser.mode != Mode::Credits {
        return;
    }
    let (Ok(mut play), Ok(window)) = (roll.single_mut(), windows.single()) else {
        return;
    };
    let data = data.into_inner();
    let source = &data.credits;
    play.frame = play.frame.wrapping_add(1);
    if !play.frame.is_multiple_of(source.frames) {
        return;
    }
    let size = window.physical_size().as_vec2();
    let scale = window.scale_factor();
    let dir = if source.down { 1.0 } else { -1.0 };
    let step = num_traits::cast::<_, f32>(source.rate).expect("credits pixel scroll step");
    play.lines.retain_mut(|line| {
        line.y += dir * step;
        if (source.down && line.y > size.y) || (!source.down && line.y + line.height + 2.0 < 0.0) {
            for &id in &line.labels {
                commands.entity(id).despawn();
            }
            return false;
        }
        let fade = ((line.y.min(size.y - line.y)) * 3.0 / size.y.max(1.)).clamp(0., 1.);
        for &id in &line.labels {
            if let Ok((mut node, mut color, mut shadow)) = labels.get_mut(id) {
                node.top = px(line.y / scale);
                color.0 = source.colors[source.lines[line.index].face].with_alpha(fade);
                shadow.color = Color::BLACK.with_alpha(fade);
            }
        }
        true
    });
    if let Some(last) = play.lines.last()
        && (if source.down {
            last.y < 0.
        } else {
            last.y + last.height + 2. > size.y
        })
    {
        return;
    }
    let index = play.next;
    let Some(line) = source.lines.get(index) else {
        if play.lines.is_empty() {
            browser.pending.push_back(Action::Back);
        }
        return;
    };
    let font = source.fonts[line.face];
    let height = data.window_fonts.line_height(&font, size, 1.0);
    let y = if source.down { -height } else { size.y };
    let mut entities = Vec::new();
    let columns = [
        (
            line.text.as_str(),
            if line.column { 1.0 / 3.0 } else { 0.5 },
        ),
        (line.second.as_deref().unwrap_or(""), 2.0 / 3.0),
    ];
    for (text, center) in columns.into_iter().filter(|(text, _)| !text.is_empty()) {
        let span = if line.column { size.x / 3.0 } else { size.x };
        let center_x = center * size.x;
        let id = commands
            .spawn((
                Owned,
                font,
                Text::new(text),
                TextFont::default(),
                TextLayout::justify(Justify::Center),
                TextColor(Color::NONE),
                TextShadow {
                    offset: Vec2::splat(1. / scale),
                    color: Color::NONE,
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: px((center_x - span / 2.) / scale),
                    top: px(y / scale),
                    width: px(span / scale),
                    ..default()
                },
                ZIndex(65),
            ))
            .id();
        entities.push(id);
    }
    play.next += 1;
    play.lines.push(Active {
        index,
        y,
        height,
        labels: entities,
    });
}

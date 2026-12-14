use super::{Action, Browser, Dialog, Mode, credits};
use crate::{
    control_bar::library::Item,
    playtest_ui::{
        self, Layer, UiData, at, menu,
        window_geometry::{WindowBorder, WindowRect},
    },
};
use bevy::{prelude::*, ui::FocusPolicy};

#[derive(Component)]
pub(super) struct Owned;
#[derive(Component)]
pub struct DisabledButton;
pub(super) fn clear(world: &mut World) {
    let roots = world
        .query_filtered::<Entity, With<Owned>>()
        .iter(world)
        .collect::<Vec<_>>();
    for entity in roots {
        let wrapper = world
            .get::<ChildOf>(entity)
            .map(ChildOf::parent)
            .filter(|parent| {
                world
                    .get::<playtest_ui::static_text::StaticTextWindow>(*parent)
                    .is_some()
            });
        world.despawn(wrapper.unwrap_or(entity));
    }
}

fn command(name: &str) -> Option<Action> {
    Some(match name {
        "ButtonBack" => Action::Back,
        "ButtonLoad" | "ButtonLoadReplay" => Action::Load,
        "ButtonSave" => Action::Save,
        "ButtonDelete" | "ButtonDeleteReplay" => Action::Delete,
        "ButtonCopyReplay" => Action::Copy,
        name if name.ends_with("Confirm") => Action::Confirm,
        name if name.ends_with("Cancel") => Action::Cancel,
        _ => return None,
    })
}

pub(super) fn draw(commands: &mut Commands, data: &UiData, browser: &mut Browser, render: Vec2) {
    let dialog = match browser.dialog {
        Some(Dialog::Load) => "LoadConfirmParent",
        Some(Dialog::Overwrite) if browser.mode != Mode::SaveReplay => "OverwriteConfirmParent",
        Some(Dialog::Description) => "SaveDescParent",
        Some(Dialog::Delete) => "DeleteConfirmParent",
        _ if browser.replay_save.saved_until.is_some() => "PopupReplaySaved",
        _ => "",
    };
    let file = browser.mode.file();
    for item in &data.library.0[file] {
        if item
            .dialog
            .as_deref()
            .is_some_and(|parent| parent != dialog)
        {
            continue;
        }
        let short = item
            .name
            .split_once(':')
            .expect("validated WND namespace")
            .1;
        let area = item.window.area;
        let order = if item.dialog.is_some() {
            78
        } else {
            browser.base_order()
        };
        let font = item
            .label
            .as_ref()
            .filter(|_| short.is_empty())
            .map_or_else(
                || data.window_fonts.window(&item.name),
                |key| data.window_fonts.label(&format!("{file}.wnd"), key),
            );
        match item.kind.as_str() {
            "PUSHBUTTON" => button(commands, data, browser, item, short, font, order),
            "SCROLLLISTBOX" => list(commands, data, browser, item, render),
            "ENTRYFIELD" | "TEXTENTRY" if matches!(short, "EntryDesc" | "TextEntryReplayName") => {
                browser.capacity = item.entry.expect("authored text entry").capacity;
                let field = super::entry::spawn(commands, data, item, order + 1);
                if browser.mode == Mode::SaveReplay && browser.dialog.is_some() {
                    commands.entity(field).remove::<playtest_ui::Action>();
                }
            }
            "STATICTEXT" => {
                commands.spawn((
                    Owned,
                    Layer::Library,
                    WindowRect(area),
                    at(area),
                    ZIndex(order + 1),
                    playtest_ui::text(&item.window.text, font.points),
                    font,
                ));
            }
            _ => {
                let mut entity = commands.spawn((
                    Owned,
                    Layer::Library,
                    WindowRect(area),
                    at(area),
                    ZIndex(order),
                ));
                if short == "WinTextDraw" {
                    entity.insert(credits::Playback::default());
                } else if let Some(image) = &item.window.image {
                    entity.insert(data.image(image));
                } else {
                    entity.insert((
                        WindowBorder,
                        BackgroundColor(item.window.background),
                        BorderColor::all(item.window.border),
                    ));
                }
            }
        }
    }
    if browser.mode == Mode::Credits {
        return;
    }
    if matches!(browser.mode, Mode::Replays | Mode::SaveReplay) && browser.dialog.is_some() {
        replay_dialog(commands, data, browser);
    }
    if !browser.notice.is_empty() && browser.dialog != Some(Dialog::Error) {
        browser_notice(commands, data, browser);
    }
}

fn browser_notice(commands: &mut Commands, data: &UiData, browser: &Browser) {
    let rect = Rect::new(70., 460., 730., 490.);
    let list = if browser.mode == Mode::Replays {
        "ListboxReplayFiles"
    } else {
        "ListboxGames"
    };
    let file = browser.mode.file();
    let font = data.window_fonts.window(&format!("{file}.wnd:{list}"));
    commands.spawn((
        Owned,
        WindowRect(rect),
        at(rect),
        ZIndex(77),
        playtest_ui::text(&browser.notice, font.points),
        font,
    ));
}

fn button(
    commands: &mut Commands,
    data: &UiData,
    browser: &Browser,
    item: &Item,
    short: &str,
    font: crate::control_bar::font_data::WindowFont,
    order: i32,
) {
    let Some(action) = command(short) else {
        return;
    };
    let allowed = match action {
        Action::Save => {
            browser.mode == Mode::SaveLoad
                || (browser.mode == Mode::SaveReplay && !browser.entry.is_empty())
        }
        Action::Load | Action::Delete | Action::Copy => {
            browser.current().is_some_and(|e| e.path.is_some())
        }
        _ => true,
    };
    let id = menu::button_at_size(
        commands,
        data,
        playtest_ui::Action::Library(action),
        Layer::Library,
        item.window.area,
        &item.window.text,
        font,
    );
    commands.entity(id).insert((Owned, ZIndex(order + 2)));
    let disabled = (!allowed && browser.mode != Mode::Replays)
        || (browser.mode != Mode::SaveReplay && browser.dialog.is_some() && item.dialog.is_none());
    let modal =
        browser.mode == Mode::SaveReplay && browser.dialog.is_some() && item.dialog.is_none();
    if disabled || modal {
        commands.entity(id).remove::<playtest_ui::Action>();
    }
    if disabled {
        commands.entity(id).insert(DisabledButton);
    }
    super::caption::attach(commands, id, item.window.text_states);
}

// GadgetListBox computes every cell's wrapped text height before deriving scroll bounds.
pub(super) fn measure(
    world: &mut World,
    data: &UiData,
    browser: &mut Browser,
    render: Vec2,
) -> Result<(), String> {
    let Some(item) = data.library.0[browser.mode.file()]
        .iter()
        .find(|item| item.kind == "SCROLLLISTBOX")
    else {
        return Ok(());
    };
    let pixel = Vec2::new(800.0, 600.0) / render.max(Vec2::ONE);
    let area = item.window.area;
    let physical = Rect::from_corners(area.min / pixel, area.max / pixel);
    let rows = browser.rows.iter().map(|entry| {
        values(data, browser.mode, item, entry)
            .into_iter()
            .zip(&item.columns)
            .map(|(value, &percentage)| (value, column_width(physical.width(), percentage) - 7.))
            .collect()
    });
    let heights = crate::render::fonts::measure_file_rows(
        world,
        data,
        &data.window_fonts.window(&item.name),
        render,
        rows,
    )?;
    browser.scroll.configure(physical, heights);
    Ok(())
}

fn column_width(list_width: f32, percentage: f32) -> f32 {
    ((list_width - 20.) * percentage / 100.).floor()
}

fn values(data: &UiData, mode: Mode, item: &Item, entry: &super::files::Entry) -> Vec<String> {
    let name = if entry.path.is_none() {
        data.label("GUI:NewSaveGame")
    } else if matches!(mode, Mode::Replays | Mode::SaveReplay)
        && entry.name.eq_ignore_ascii_case("LastReplay")
    {
        data.label("GUI:LastReplay")
    } else {
        &entry.name
    };
    let timestamp = format!("{} {}", entry.time, entry.date);
    let cells = if !matches!(mode, Mode::Replays | Mode::SaveReplay) {
        vec![name, entry.time.as_str(), entry.date.as_str()]
    } else if item.columns.len() == 4 {
        vec![name, &timestamp, &entry.version, &entry.map_title]
    } else {
        vec![
            name,
            &entry.time,
            &entry.date,
            &entry.version,
            &entry.map_title,
        ]
    };
    cells.into_iter().map(str::to_owned).collect()
}

fn list(commands: &mut Commands, data: &UiData, browser: &Browser, item: &Item, render: Vec2) {
    let area = item.window.area;
    commands.spawn((
        Owned,
        Layer::Library,
        WindowRect(area),
        WindowBorder,
        at(area),
        BackgroundColor(item.window.background),
        BorderColor::all(item.window.border),
        ZIndex(browser.base_order() + 1),
    ));
    let pixel = Vec2::new(800.0, 600.0) / render.max(Vec2::ONE);
    let physical = Rect::from_corners(area.min / pixel, area.max / pixel);
    let track = 23.0 * pixel.x;
    let right = area.max.x - track;
    for (slot, entry) in browser.rows.iter().enumerate().skip(browser.scroll.first()) {
        let top = browser.scroll.top(slot);
        let line = top * pixel.y;
        let row_height = (browser.scroll.top(slot + 1) - top) * pixel.y;
        let inset = 4.0 * pixel.y;
        let clip_top = area.min.y + inset;
        let y = browser.scroll.display().mul_add(-pixel.y, clip_top + line);
        if y >= area.max.y {
            break;
        }
        let top = y.max(area.min.y);
        let bottom = (y + row_height).min(area.max.y);
        if bottom <= top {
            continue;
        }
        let rect = Rect::new(area.min.x, top, right, bottom);
        let selected = browser.selected == Some(slot);
        let parent = commands
            .spawn((
                Owned,
                Layer::Library,
                Button,
                playtest_ui::ReleaseButton { armed: false },
                playtest_ui::Action::Library(Action::Row(slot)),
                WindowRect(rect),
                Node {
                    overflow: Overflow::clip(),
                    ..at(rect)
                },
                ZIndex(browser.base_order() + 2),
            ))
            .id();
        if browser.mode == Mode::SaveReplay && browser.dialog.is_some() {
            commands.entity(parent).remove::<playtest_ui::Action>();
        }
        if selected {
            highlight(commands, data, parent);
        }
        let row = Rect::new(0., y - top, rect.width(), y - top + row_height);
        cells(
            commands,
            data,
            browser.mode,
            (item, entry),
            parent,
            row,
            pixel,
        );
    }
    scrollbar(commands, data, browser, physical, pixel);
}
fn cells(
    commands: &mut Commands,
    data: &UiData,
    mode: Mode,
    (item, entry): (&Item, &super::files::Entry),
    parent: Entity,
    rect: Rect,
    pixel: Vec2,
) {
    let font = data.window_fonts.window(&item.name);
    let mut x = rect.min.x;
    for (column, (&width, value)) in item
        .columns
        .iter()
        .zip(values(data, mode, item, entry))
        .enumerate()
    {
        // The source subtracts the 20-pixel slider before integer division.
        // The visible row highlight also leaves three pixels beside the slider.
        let span = column_width(rect.width() / pixel.x + 23., width) * pixel.x;
        let next = x + span;
        // W3DListBox clips the displayed string to its whole column. Bevy
        // applies a node's overflow to its children, including their shadows.
        let clip = Rect::new(x, rect.min.y, next, rect.max.y - pixel.y);
        let column_parent = commands
            .spawn((
                ChildOf(parent),
                WindowRect(clip),
                Node {
                    overflow: Overflow::clip(),
                    ..at(clip)
                },
                FocusPolicy::Pass,
            ))
            .id();
        let text_area = Rect::new(5. * pixel.x, 0., pixel.x.mul_add(-2., span), clip.height());
        commands.spawn((
            ChildOf(column_parent),
            WindowRect(text_area),
            at(text_area),
            Text::new(value),
            font,
            TextFont::default(),
            TextShadow {
                offset: Vec2::ONE,
                color: Color::BLACK,
            },
            TextColor(
                if matches!(mode, Mode::Replays | Mode::SaveReplay)
                    && column + 1 == item.columns.len()
                    && entry.missing_map
                {
                    if entry.compatible {
                        Color::srgb_u8(243, 24, 24)
                    } else {
                        Color::srgb_u8(128, 32, 32)
                    }
                } else if entry.compatible {
                    item.window.text_color
                } else {
                    Color::srgb_u8(128, 128, 128)
                },
            ),
            TextLayout::default(),
            ZIndex(63),
            FocusPolicy::Pass,
        ));
        x = next;
    }
}

fn highlight(commands: &mut Commands, data: &UiData, parent: Entity) {
    use menu::artwork::{Family, Section, Strip, piece};
    let caps = Vec2::new(
        data.image_size("ListBoxHiliteItemLeftEnd").x,
        data.image_size("ListBoxHiliteItemRightEnd").x,
    );
    for (section, part) in [
        (Section::Left, "LeftEnd"),
        (Section::Center, "RepeatingCenter"),
        (Section::Remainder, "SmallRepeatingCenter"),
        (Section::Right, "RightEnd"),
    ] {
        let images = [
            "ListBoxHiliteItem",
            "ListBoxHiliteSelectedItem",
            "ListBoxHiliteSelectedItem",
        ]
        .map(|prefix| format!("{prefix}{part}"));
        piece(
            commands,
            data,
            parent,
            images,
            Strip::new(
                parent,
                section,
                caps,
                0.,
                data.image_size("ListBoxHiliteItemRepeatingCenter").x,
                Family::ListBox,
            ),
        );
    }
}

fn scrollbar(
    commands: &mut Commands,
    data: &UiData,
    browser: &Browser,
    physical: Rect,
    pixel: Vec2,
) {
    let track = crate::content::map_selection::list_track(physical);
    let thumb = browser.scroll.thumb();
    for (rect, action, image) in [
        (
            Rect::new(
                track.min.x,
                physical.min.y + 2.,
                track.max.x,
                physical.min.y + 24.,
            ),
            Action::Scroll(-1),
            "VSliderUpButtonEnabled",
        ),
        (
            Rect::new(
                track.min.x,
                physical.max.y - 24.,
                track.max.x,
                physical.max.y - 2.,
            ),
            Action::Scroll(1),
            "VSliderDownButtonEnabled",
        ),
        (
            Rect::from_corners(track.min, Vec2::new(track.max.x, thumb.min.y)),
            Action::Slider,
            "BlackSquare",
        ),
        (
            Rect::from_corners(Vec2::new(track.min.x, thumb.max.y), track.max),
            Action::Slider,
            "BlackSquare",
        ),
        (thumb, Action::Slider, "ScrollBarThumbEnabled"),
    ] {
        let rect = Rect::from_corners(rect.min * pixel, rect.max * pixel);
        let id = commands
            .spawn((
                Owned,
                Layer::Library,
                Button,
                playtest_ui::ReleaseButton { armed: false },
                playtest_ui::Action::Library(action),
                WindowRect(rect),
                at(rect),
                ZIndex(browser.base_order() + 4),
            ))
            .id();
        if browser.mode == Mode::SaveReplay && browser.dialog.is_some() {
            commands.entity(id).remove::<playtest_ui::Action>();
        }
        let images =
            ["Enabled", "Hilite", "HiliteSelected"].map(|state| image.replace("Enabled", state));
        let part = commands
            .spawn((
                playtest_ui::MenuButtonPart { parent: id, images },
                data.image(image),
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                FocusPolicy::Pass,
            ))
            .id();
        commands.entity(id).add_child(part);
    }
}

fn replay_dialog(commands: &mut Commands, data: &UiData, browser: &Browser) {
    let (title, message) = match browser.dialog {
        Some(Dialog::Copy) => ("GUI:CopyReplay", "GUI:AreYouSureCopy"),
        Some(Dialog::Overwrite) if browser.mode == Mode::SaveReplay => {
            ("GUI:OverwriteReplayTitle", "GUI:OverwriteReplay")
        }
        Some(Dialog::Error) => ("GUI:Error", browser.notice.as_str()),
        Some(Dialog::Delete) => ("GUI:DeleteFile", "GUI:AreYouSureDelete"),
        Some(Dialog::ReplayVersion) => ("GUI:OlderReplayVersionTitle", "GUI:OlderReplayVersion"),
        Some(Dialog::MissingMap) => ("GUI:ReplayMapNotFoundTitle", "GUI:ReplayMapNotFound"),
        Some(Dialog::InvalidReplay) => ("GUI:ReplayLoadFailedTitle", "GUI:ReplayLoadFailed"),
        Some(Dialog::NoSelection) => ("GUI:NoFileSelected", "GUI:PleaseSelectAFile"),
        _ => return,
    };
    let window = |name: &str| data.windows[&format!("MessageBox.wnd:{name}")];
    for entity in menu::dialog::frame(commands, data, "MessageBox.wnd", 80) {
        commands.entity(entity).insert((Owned, Layer::Library));
    }
    for (name, label) in [("StaticTextTitle", title), ("StaticTextMessage", message)] {
        let area = window(name);
        let font = data.window_fonts.window(&format!("MessageBox.wnd:{name}"));
        commands.spawn((
            Owned,
            Layer::Library,
            WindowRect(area),
            at(area),
            playtest_ui::text(replay_label(data, label), font.points),
            font,
            ZIndex(82),
        ));
    }
    let buttons: &[_] = if matches!(
        browser.dialog,
        Some(Dialog::NoSelection | Dialog::InvalidReplay | Dialog::MissingMap | Dialog::Error)
    ) {
        &[("ButtonOk", "ButtonOk", Action::Confirm, "GUI:Ok")]
    } else if matches!(
        browser.dialog,
        Some(Dialog::ReplayVersion | Dialog::Overwrite)
    ) {
        &[
            ("ButtonOk", "ButtonOk", Action::Confirm, "GUI:Ok"),
            ("ButtonCancel", "ButtonCancel", Action::Cancel, "GUI:Cancel"),
        ]
    } else {
        &[
            ("ButtonYes", "ButtonOk", Action::Confirm, "GUI:Yes"),
            ("ButtonNo", "ButtonCancel", Action::Cancel, "GUI:No"),
        ]
    };
    for &(name, position, action, label) in buttons {
        let start = window(position).min;
        let area = Rect::from_corners(start, start + window(name).size());
        let entity = menu::button_at_size(
            commands,
            data,
            playtest_ui::Action::Library(action),
            Layer::Library,
            area,
            data.label(label),
            data.window_fonts.window(&format!("MessageBox.wnd:{name}")),
        );
        commands.entity(entity).insert((Owned, ZIndex(83)));
    }
}

fn replay_label<'a>(data: &'a UiData, label: &'a str) -> &'a str {
    data.labels.get(&label.to_ascii_lowercase()).map_or_else(
        || match label {
            "GUI:ReplayLoadFailedTitle" => "REPLAY CANNOT BE LOADED",
            "GUI:ReplayLoadFailed" => "The replay file could not be opened or is invalid.",
            "GUI:ReplayMapNotFoundTitle" => "MAP NOT FOUND",
            "GUI:ReplayMapNotFound" => {
                "This replay cannot be loaded because the map was not found on this device."
            }
            other => other,
        },
        String::as_str,
    )
}

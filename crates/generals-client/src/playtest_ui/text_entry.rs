//! Native text entry consumes keyboard and IME messages in window order.
use bevy::{
    input::{ButtonState, keyboard::Key},
    prelude::*,
    window::{Ime, WindowEvent},
};

pub(super) fn edit_text(
    composition: &mut String,
    name: &mut String,
    event: &WindowEvent,
    window: Entity,
    maximum: usize,
    modified: bool,
) {
    match event {
        WindowEvent::Ime(Ime::Preedit {
            window: target,
            value,
            ..
        }) if *target == window => {
            composition.clone_from(value);
        }
        WindowEvent::Ime(Ime::Commit {
            window: target,
            value,
        }) if *target == window => {
            composition.clear();
            append_bounded(name, value, maximum);
        }
        WindowEvent::Ime(Ime::Disabled { window: target }) if *target == window => {
            composition.clear();
        }
        WindowEvent::KeyboardInput(event)
            if event.window == window
                && composition.is_empty()
                && event.state == ButtonState::Pressed
                && !modified =>
        {
            match event.logical_key {
                Key::Backspace => {
                    name.pop();
                }
                Key::Tab
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::Enter => {}
                _ => {
                    if let Some(value) = &event.text {
                        append_bounded(name, value, maximum);
                    }
                }
            }
        }
        _ => {}
    }
}

pub(super) fn append_bounded(name: &mut String, value: &str, maximum: usize) {
    let mut count = name.encode_utf16().count();
    for character in value.chars().filter(|character| !character.is_control()) {
        if count + character.len_utf16() > maximum {
            break;
        }
        name.push(character);
        count += character.len_utf16();
    }
}

// W3DTextEntry.cpp: drawTextEntryText and the image-draw text/caret margins.
use super::menu::artwork::ENTRY_INSET as CLIP_INSET_PIXELS;
use super::menu::artwork::ENTRY_TEXT_OFFSET;
const CARET_OFFSET_PIXELS: i32 = 7;
const CARET_INSET_PIXELS: f32 = 3.0;
const CARET_WIDTH_PIXELS: f32 = 2.0;

pub(super) fn position_content(
    (geometry, transform): (&ComputedNode, &UiGlobalTransform),
    measured: Vec2,
    arrow: f32,
    window: &mut Window,
    node: &mut Mut<Node>,
    clip: &mut Mut<Node>,
    caret: &mut Mut<Node>,
) {
    let inverse_scale = geometry.inverse_scale_factor();
    // W3DTextEntry uses integer physical pixels for its 5px margins,
    // half-width scrolling and +2px text/+7px caret positions. Reserve the
    // own-slot combo arrow in that same frame, then return to Bevy logical UI.
    let content = super::menu::artwork::entry_content_with_arrow(geometry, transform, arrow);
    let content_width = content.size().as_ivec2().x;
    let measured = (measured / inverse_scale).as_ivec2();
    let offset = text_offset(measured.x, content_width);
    let physical_positions = IVec2::new(
        i32::from(ENTRY_TEXT_OFFSET) - offset,
        CARET_OFFSET_PIXELS + measured.x - offset,
    )
    .as_vec2();
    let positions = physical_positions * inverse_scale;
    let origin = transform.translation - geometry.size() * 0.5;
    window.ime_position = (origin
        + Vec2::new(
            physical_positions.y,
            CARET_INSET_PIXELS + measured.as_vec2().y,
        ))
        * inverse_scale;
    node.reborrow()
        .map_unchanged(|node| &mut node.left)
        .set_if_neq(px(positions.x));
    let next_clip = Node {
        left: px(CLIP_INSET_PIXELS * inverse_scale),
        right: px((CLIP_INSET_PIXELS + arrow) * inverse_scale),
        top: px(CLIP_INSET_PIXELS * inverse_scale),
        height: px(measured.as_vec2().y * inverse_scale),
        ..clip.clone()
    };
    clip.set_if_neq(next_clip);
    let next_caret = Node {
        left: px(positions.y),
        top: px(CARET_INSET_PIXELS * inverse_scale),
        bottom: px(CARET_INSET_PIXELS * inverse_scale),
        width: px(CARET_WIDTH_PIXELS * inverse_scale),
        ..caret.clone()
    };
    caret.set_if_neq(next_caret);
}

pub(super) fn text_offset(text_width: i32, width: i32) -> i32 {
    let half = (width / 2).max(1);
    if text_width < width {
        0
    } else {
        (text_width / half - 1) * half
    }
}

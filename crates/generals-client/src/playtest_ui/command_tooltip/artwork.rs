//! `W3DControlBar.cpp::W3DCommandBarHelpPopupDraw`: physical caps and tiled center.
use crate::control_bar::UiData;
use bevy::prelude::*;

#[derive(Component)]
pub struct Slice {
    panel: Entity,
    section: Section,
    top_height: f32,
    bottom_height: f32,
}

enum Section {
    Top,
    Middle,
    Bottom,
}

pub(super) fn setup(commands: &mut Commands, panel: Entity, data: &UiData) {
    let top_height = data.image_size("Helpbox-top").y;
    let bottom_height = data.image_size("Helpbox-bottom").y;
    for (section, name) in [
        (Section::Top, "Helpbox-top"),
        (Section::Middle, "Helpbox-middle"),
        (Section::Bottom, "Helpbox-bottom"),
    ] {
        let child = commands
            .spawn((
                Slice {
                    panel,
                    section,
                    top_height,
                    bottom_height,
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                data.command_popup_image(name),
                bevy::ui::FocusPolicy::Pass,
                ZIndex(0),
            ))
            .id();
        commands.entity(panel).add_child(child);
    }
}

type Parents<'w, 's> = Query<
    'w,
    's,
    (&'static ComputedNode, &'static UiGlobalTransform),
    (With<super::Panel>, Without<Slice>),
>;
type Slices<'w, 's> = Query<
    'w,
    's,
    (
        &'static Slice,
        &'static mut ComputedNode,
        &'static mut UiGlobalTransform,
        &'static mut ImageNode,
    ),
    Without<super::Panel>,
>;

/// Run after Layout and before `PostLayout` clipping, matching native screen pixels.
pub fn update(parents: Parents, mut slices: Slices) {
    for (slice, mut node, mut transform, mut image) in &mut slices {
        let Ok((parent, parent_transform)) = parents.get(slice.panel) else {
            continue;
        };
        let height = parent.size().y;
        let bottom = height - slice.bottom_height;
        // The source's short-window branch anchors both complete caps at the
        // bottom even when the top begins above the parent. It draws no center.
        let top = if height <= slice.top_height + slice.bottom_height {
            bottom - slice.top_height
        } else {
            0.0
        };
        let (begin, end) = match slice.section {
            Section::Top => (top, top + slice.top_height),
            Section::Middle => (slice.top_height, bottom.max(slice.top_height)),
            Section::Bottom => (bottom, height),
        };
        let size = Vec2::new(parent.size().x, end - begin);
        if node.size != size {
            node.size = size;
        }
        let mut affine = **parent_transform;
        affine.translation.y += height.mul_add(-0.5, size.y.mul_add(0.5, begin));
        transform.set_if_neq(affine.into());
        let mode = if matches!(slice.section, Section::Middle) {
            // The renderer repeats the complete source-height image and clips
            // its final fractional repetition, as the original clip region does.
            NodeImageMode::Tiled {
                tile_x: false,
                tile_y: true,
                stretch_value: node.inverse_scale_factor(),
            }
        } else {
            NodeImageMode::Stretch
        };
        image
            .reborrow()
            .map_unchanged(|image| &mut image.image_mode)
            .set_if_neq(mode);
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/command_tooltip/artwork.rs"
    ));
}

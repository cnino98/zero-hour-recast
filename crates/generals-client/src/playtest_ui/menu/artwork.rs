//! Native horizontal gadget strips: pixel-width caps, tiled centers and clipping.
use super::{MenuButtonPart, UiData};
use bevy::prelude::*;

// W3DTextEntry.cpp445–463: margins and text offset are physical screen pixels.
pub const ENTRY_ARROW_WIDTH: f32 = 21.0;
pub const ENTRY_INSET: f32 = 5.0;
pub const ENTRY_TEXT_OFFSET: u16 = 2;

#[derive(Component)]
pub struct EntryLabel {
    pub parent: Entity,
    pub clip: Entity,
}

#[derive(Component)]
pub struct EntryClip;

pub fn entry_clip(commands: &mut Commands, parent: Entity) -> Entity {
    let clip = commands
        .spawn((
            EntryClip,
            Node {
                position_type: PositionType::Absolute,
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(1),
        ))
        .id();
    commands.entity(parent).add_child(clip);
    clip
}

pub fn entry_content(node: &ComputedNode, transform: &UiGlobalTransform) -> Rect {
    entry_content_with_arrow(node, transform, ENTRY_ARROW_WIDTH)
}

pub fn entry_content_with_arrow(
    node: &ComputedNode,
    transform: &UiGlobalTransform,
    arrow: f32,
) -> Rect {
    let bounds = Rect::from_center_size(transform.translation, node.size());
    let min = bounds.min + Vec2::splat(ENTRY_INSET);
    Rect {
        min,
        max: Vec2::new(
            (bounds.max.x - arrow - ENTRY_INSET).max(min.x),
            bounds.max.y - ENTRY_INSET,
        ),
    }
}

type EntryParents<'w, 's> = Query<
    'w,
    's,
    (&'static ComputedNode, &'static UiGlobalTransform),
    (Without<EntryLabel>, Without<EntryClip>),
>;
type EntryLabels<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntryLabel,
        &'static mut ComputedNode,
        &'static mut UiGlobalTransform,
    ),
    Without<EntryClip>,
>;
type EntryClips<'w, 's> = Query<
    'w,
    's,
    (&'static mut ComputedNode, &'static mut UiGlobalTransform),
    (With<EntryClip>, Without<EntryLabel>),
>;

pub fn align_entry_labels(parents: EntryParents, mut labels: EntryLabels, mut clips: EntryClips) {
    for (entry, mut label, mut transform) in &mut labels {
        let Ok((parent, parent_transform)) = parents.get(entry.parent) else {
            continue;
        };
        let Ok((mut clip, mut clip_transform)) = clips.get_mut(entry.clip) else {
            continue;
        };
        let bounds = entry_content(parent, parent_transform);
        let size = Vec2::new(bounds.width(), label.size().y);
        if label.size != size {
            label.size = size;
        }
        if clip.size != size {
            clip.size = size;
        }
        let mut affine = **parent_transform;
        affine.translation = bounds.min + size * 0.5;
        clip_transform.set_if_neq(affine.into());
        affine.translation.x += f32::from(ENTRY_TEXT_OFFSET);
        transform.set_if_neq(affine.into());
    }
}

pub enum Family {
    PushButton,
    ListBox,
    TextEntry,
    RadioButton,
}

pub enum Section {
    Left,
    Center,
    Remainder,
    Right,
    Arrow,
}

#[derive(Component)]
pub struct Strip {
    parent: Entity,
    section: Section,
    left: f32,
    right: f32,
    arrow: f32,
    center: f32,
    family: Family,
}

pub fn piece(
    commands: &mut Commands,
    data: &UiData,
    parent: Entity,
    images: [String; 3],
    strip: Strip,
) -> Entity {
    let child = commands
        .spawn((
            data.image(&images[0]),
            MenuButtonPart { parent, images },
            strip,
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(child);
    child
}

impl Strip {
    pub const fn new(
        parent: Entity,
        section: Section,
        caps: Vec2,
        arrow: f32,
        center: f32,
        family: Family,
    ) -> Self {
        Self {
            parent,
            section,
            left: caps.x,
            right: caps.y,
            arrow,
            center,
            family,
        }
    }

    fn edges(&self, width: f32) -> Vec2 {
        let mut end = (width - self.arrow).max(0.0);
        // W3DListBox::drawHiliteBar expands narrow artwork to the cap sum.
        // W3DPushButton instead divides the actual width between its two caps;
        // TextEntry and RadioButton keep source-sized caps even when overlapping.
        if matches!(self.family, Family::ListBox) {
            end = end.max(self.left + self.right);
        }
        let narrow_button =
            matches!(self.family, Family::PushButton) && end <= self.left + self.right;
        let left = if narrow_button {
            (end * 0.5).trunc()
        } else {
            self.left
        };
        let right = if narrow_button {
            left
        } else {
            end - self.right
        };
        let center_end = right.max(left);
        let tiled = if matches!(self.family, Family::ListBox | Family::TextEntry) {
            let tiled_width = ((center_end - left) / self.center).floor() * self.center;
            left + tiled_width
        } else {
            center_end
        };
        match self.section {
            Section::Left => Vec2::new(0.0, left),
            Section::Center => Vec2::new(left, tiled),
            Section::Remainder => Vec2::new(tiled, center_end),
            Section::Right => Vec2::new(right, end),
            Section::Arrow => Vec2::new(end, width),
        }
    }
}

/// Draw from one physical coordinate frame after UI layout, before clipping.
pub fn align(
    parents: Query<(&ComputedNode, &UiGlobalTransform), Without<Strip>>,
    mut parts: Query<(
        &Strip,
        &mut ComputedNode,
        &mut UiGlobalTransform,
        &mut ImageNode,
    )>,
) {
    for (strip, mut node, mut transform, mut image) in &mut parts {
        let Ok((parent, parent_transform)) = parents.get(strip.parent) else {
            continue;
        };
        let bounds = Rect::from_center_size(parent_transform.translation, parent.size());
        let edges = strip.edges(parent.size().x);
        // Native gadget routines use integer screen positions and image widths.
        // Adjacent pieces round the same shared edges, never independent widths.
        let edge = |offset: f32| (bounds.min.x + offset + 0.5).floor();
        let left = if edges.x == 0.0 {
            bounds.min.x
        } else {
            edge(edges.x)
        };
        let right = if edges.y.to_bits() == parent.size().x.to_bits() {
            bounds.max.x
        } else {
            edge(edges.y)
        };
        let size = Vec2::new(right - left, parent.size().y);
        if node.size != size {
            node.size = size;
        }
        let mut affine = **parent_transform;
        let half_width = size.x * 0.5;
        affine.translation.x = left + half_width;
        transform.set_if_neq(affine.into());
        let mode = if matches!(strip.section, Section::Center | Section::Remainder) {
            NodeImageMode::Tiled {
                tile_x: true,
                tile_y: false,
                stretch_value: node.inverse_scale_factor(),
            }
        } else {
            NodeImageMode::Stretch
        };
        if image.image_mode != mode {
            image.image_mode = mode;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(family: Family) -> Strip {
        Strip::new(
            Entity::PLACEHOLDER,
            Section::Left,
            Vec2::new(8.0, 12.0),
            0.0,
            20.0,
            family,
        )
    }

    fn assert_caps(mut strip: Strip, left: Vec2, right: Vec2, center: Vec2) {
        assert_eq!(strip.edges(13.0), left);
        strip.section = Section::Right;
        assert_eq!(strip.edges(13.0), right);
        strip.section = Section::Center;
        assert_eq!(strip.edges(13.0), center);
        strip.section = Section::Remainder;
        assert_eq!(strip.edges(13.0).x.to_bits(), strip.edges(13.0).y.to_bits());
    }

    #[test]
    fn narrow_gadgets_keep_their_distinct_source_cap_rules() {
        // W3DPushButton uses integer size.x / 2, even for unequal image caps.
        assert_caps(
            strip(Family::PushButton),
            Vec2::new(0.0, 6.0),
            Vec2::new(6.0, 13.0),
            Vec2::splat(6.0),
        );
        // W3DListBox expands only the draw width to the sum of the cap images.
        assert_caps(
            strip(Family::ListBox),
            Vec2::new(0.0, 8.0),
            Vec2::new(8.0, 20.0),
            Vec2::splat(8.0),
        );
        // TextEntry/RadioButton keep image widths and draw overlapping caps.
        for family in [Family::TextEntry, Family::RadioButton] {
            assert_caps(
                strip(family),
                Vec2::new(0.0, 8.0),
                Vec2::new(1.0, 13.0),
                Vec2::splat(8.0),
            );
        }
    }

    #[test]
    fn full_centers_and_small_remainder_keep_source_pixel_widths() {
        for family in [Family::TextEntry, Family::ListBox] {
            let mut strip = strip(family);
            strip.section = Section::Center;
            assert_eq!(strip.edges(75.0), Vec2::new(8.0, 48.0));
            strip.section = Section::Remainder;
            assert_eq!(strip.edges(75.0), Vec2::new(48.0, 63.0));
            strip.section = Section::Right;
            assert_eq!(strip.edges(75.0), Vec2::new(63.0, 75.0));
        }
    }
}

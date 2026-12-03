//! Ordered native button messages, independent of display-frame coalescing.
use super::{Action, Dropdown, MenuButtonPart, NativeList, ReleaseButton};
use bevy::{
    camera::{NormalizedRenderTarget, RenderTarget},
    ecs::{entity::ContainsEntity, system::SystemParam},
    input::ButtonState,
    prelude::*,
    ui::{ComputedUiRenderTargetInfo, ComputedUiTargetCamera, FocusPolicy, OverrideClip, UiStack},
    window::{PrimaryWindow, WindowEvent},
};
use std::collections::BTreeSet;

// GameWindowManager grabs the native gadget, not a visual list row. A combo
// arrow is a pushbutton; its read-only body handles LEFT_UP without grabbing.
enum Grab {
    Button(Entity),
    Combo(Dropdown),
    Other,
    Cancelled,
}

#[derive(Resource, Default)]
pub struct Releases {
    window: Option<Entity>,
    cursor: Option<Vec2>,
    focused: bool,
    dpi: f64,
    grab: Option<Grab>,
    shape: Option<(UVec2, u32, u32)>,
    clicked: Vec<Entity>,
    pressed: BTreeSet<Entity>,
}

impl Releases {
    pub(super) fn take_clicks(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.clicked)
    }

    // Independent gadget consumers share this frame's ordered releases. collect()
    // clears any unconsumed entries before reading the next frame's native events.
    pub(super) fn take_clicks_for(
        &mut self,
        mut accepts: impl FnMut(Entity) -> bool,
    ) -> Vec<Entity> {
        let mut selected = Vec::new();
        for entity in self.take_clicks() {
            if accepts(entity) {
                selected.push(entity);
            } else {
                self.clicked.push(entity);
            }
        }
        selected
    }

    pub(super) fn pressed(&self, entity: Entity) -> bool {
        self.pressed.contains(&entity)
    }

    fn press(
        &mut self,
        window_entity: Entity,
        cursor: Option<Vec2>,
        geometry: &Geometry,
        buttons: &mut Query<(Entity, &mut ReleaseButton)>,
    ) {
        cancel(buttons);
        self.grab = if let Some(point) = cursor {
            if let Some(entity) = geometry.top(window_entity, point) {
                let grab = geometry.press(entity, window_entity, point);
                if let Ok((_, mut button)) = buttons.get_mut(entity) {
                    button.armed = true;
                    self.pressed.insert(entity);
                    grab
                } else if matches!(grab.as_ref(), Some(Grab::Combo(_))) {
                    grab
                } else {
                    Some(Grab::Other)
                }
            } else {
                None
            }
        } else {
            Some(Grab::Cancelled)
        };
    }

    fn release(
        &mut self,
        window_entity: Entity,
        cursor: Option<Vec2>,
        geometry: &Geometry,
        buttons: &mut Query<(Entity, &mut ReleaseButton)>,
    ) {
        let grab = self.grab.take();
        let clicked = cursor.and_then(|point| match grab.as_ref() {
            Some(Grab::Button(entity)) => {
                let armed = buttons.get(*entity).is_ok_and(|(_, button)| button.armed);
                let header = geometry
                    .nodes
                    .get(*entity)
                    .is_ok_and(|(_, _, _, _, _, _, action)| {
                        matches!(action, Some(Action::ToggleDropdown(_)))
                    });
                (armed
                    && geometry.hit(*entity, window_entity, point)
                    && (!header || geometry.arrow(*entity, window_entity, point)))
                .then_some(*entity)
            }
            Some(grab @ Grab::Combo(_)) => geometry.list_row(grab, window_entity, point),
            Some(Grab::Other | Grab::Cancelled) => None,
            None => geometry.ungrabbed_release(window_entity, point),
        });
        if let Some(entity) = clicked {
            self.clicked.push(entity);
        }
        cancel(buttons);
    }
}

type HitNode = (
    &'static ComputedNode,
    &'static UiGlobalTransform,
    &'static InheritedVisibility,
    &'static FocusPolicy,
    &'static ComputedUiTargetCamera,
    &'static ComputedUiRenderTargetInfo,
    Option<&'static Action>,
);

#[derive(SystemParam)]
pub(super) struct Geometry<'w, 's> {
    stack: Res<'w, UiStack>,
    nodes: Query<'w, 's, HitNode>,
    clips: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static Node,
        ),
    >,
    parents: Query<'w, 's, &'static ChildOf, Without<OverrideClip>>,
    cameras: Query<'w, 's, (&'static Camera, &'static RenderTarget)>,
    scale: Res<'w, UiScale>,
    lists: Query<'w, 's, (Entity, &'static NativeList)>,
    parts: Query<
        'w,
        's,
        (
            Entity,
            &'static MenuButtonPart,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
}

impl Geometry<'_, '_> {
    fn ready(&self, window_entity: Entity, window: &Window) -> bool {
        self.stack.uinodes.iter().all(|&entity| {
            let Ok((node, _, visible, _, target, info, _)) = self.nodes.get(entity) else {
                return true;
            };
            if !visible.get() || node.is_empty() {
                return true;
            }
            let Some(target) = target.get() else {
                return false;
            };
            let Ok((camera, target)) = self.cameras.get(target) else {
                return false;
            };
            if !matches!(target.normalize(Some(window_entity)), Some(NormalizedRenderTarget::Window(target)) if target.entity() == window_entity) {
                return true;
            }
            let scale = window.scale_factor() * self.scale.0;
            camera.physical_target_size() == Some(window.physical_size())
                && camera.target_scaling_factor().is_some_and(|dpi| dpi.to_bits() == window.scale_factor().to_bits())
                && camera.physical_viewport_size() == Some(info.physical_size())
                && info.scale_factor().to_bits() == scale.to_bits()
                && node.inverse_scale_factor().to_bits() == (1.0 / scale).to_bits()
        })
    }

    fn point(&self, entity: Entity, window: Entity, cursor: Vec2) -> Option<Vec2> {
        let (_, _, _, _, target, _, _) = self.nodes.get(entity).ok()?;
        let (camera, target) = self.cameras.get(target.get()?).ok()?;
        if !matches!(target.normalize(Some(window)), Some(NormalizedRenderTarget::Window(target)) if target.entity() == window)
        {
            return None;
        }
        let origin = camera
            .physical_viewport_rect()
            .map_or(Vec2::ZERO, |rect| rect.min.as_vec2());
        Some(cursor - origin)
    }

    fn hit(&self, entity: Entity, window: Entity, cursor: Vec2) -> bool {
        let Ok((node, transform, visible, _, _, _, _)) = self.nodes.get(entity) else {
            return false;
        };
        self.point(entity, window, cursor).is_some_and(|point| {
            visible.get()
                && node.contains_point(*transform, point)
                && bevy::ui::clip_check_recursive(point, entity, &self.clips, &self.parents)
        })
    }

    fn top(&self, window: Entity, cursor: Vec2) -> Option<Entity> {
        self.stack.uinodes.iter().rev().copied().find(|&entity| {
            self.nodes
                .get(entity)
                .is_ok_and(|(_, _, _, policy, _, _, _)| *policy == FocusPolicy::Block)
                && self.hit(entity, window, cursor)
        })
    }

    fn arrow(&self, entity: Entity, window: Entity, cursor: Vec2) -> bool {
        let Some(point) = self.point(entity, window, cursor) else {
            return false;
        };
        self.parts
            .iter()
            .any(|(child, part, node, transform, visible)| {
                part.parent == entity
                    && part.images[0] == "VSliderDownButtonEnabled"
                    && visible.get()
                    && node.contains_point(*transform, point)
                    && bevy::ui::clip_check_recursive(point, child, &self.clips, &self.parents)
            })
    }

    // GadgetListBoxInput uses the release position within its grabbed list.
    fn list_row(&self, grab: &Grab, window: Entity, cursor: Vec2) -> Option<Entity> {
        if !self.lists.iter().any(|(entity, list)| {
            matches!(grab, Grab::Combo(dropdown) if *dropdown == list.0)
                && self.hit(entity, window, cursor)
        }) {
            return None;
        }
        self.stack.uinodes.iter().rev().copied().find(|&entity| {
            self.nodes
                .get(entity)
                .is_ok_and(|(_, _, _, _, _, _, action)| {
                    action.is_some_and(|action| same_list(grab, action))
                })
                && self.hit(entity, window, cursor)
        })
    }

    fn press(&self, entity: Entity, window: Entity, cursor: Vec2) -> Option<Grab> {
        if let Ok((_, list)) = self.lists.get(entity) {
            return Some(Grab::Combo(list.0));
        }
        let (_, _, _, _, _, _, action) = self.nodes.get(entity).ok()?;
        Some(match action {
            Some(Action::ChooseFaction { slot, .. }) => Grab::Combo(Dropdown::Faction(*slot)),
            Some(Action::ChooseOpponent { slot, .. }) => Grab::Combo(Dropdown::Player(*slot)),
            Some(Action::ChooseTeam { slot, .. }) => Grab::Combo(Dropdown::Team(*slot)),
            Some(Action::ChooseColor { slot, .. }) => Grab::Combo(Dropdown::Color(*slot)),
            Some(Action::ChooseStartingCash(_)) => Grab::Combo(Dropdown::StartingCash),
            Some(Action::MapRow(_)) => Grab::Other,
            Some(Action::ToggleDropdown(_)) if !self.arrow(entity, window, cursor) => return None,
            _ => Grab::Button(entity),
        })
    }

    fn ungrabbed_release(&self, window: Entity, cursor: Vec2) -> Option<Entity> {
        let entity = self.top(window, cursor)?;
        let (_, _, _, _, _, _, action) = self.nodes.get(entity).ok()?;
        match action? {
            Action::ChooseFaction { .. }
            | Action::ChooseOpponent { .. }
            | Action::ChooseTeam { .. }
            | Action::ChooseColor { .. }
            | Action::ChooseStartingCash(_) => Some(entity),
            Action::ToggleDropdown(_) if !self.arrow(entity, window, cursor) => Some(entity),
            _ => None,
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Scene<'w, 's> {
    input: ResMut<'w, Releases>,
    events: MessageReader<'w, 's, WindowEvent>,
    window: Single<'w, 's, (Entity, &'static Window), With<PrimaryWindow>>,
    geometry: Geometry<'w, 's>,
    buttons: Query<'w, 's, (Entity, &'static mut ReleaseButton)>,
}

pub(super) fn collect(scene: Scene) {
    let Scene {
        mut input,
        mut events,
        window,
        geometry,
        mut buttons,
    } = scene;
    let (window_entity, window) = window.into_inner();
    input.clicked.clear();
    input.pressed.clear();
    if input.window != Some(window_entity) {
        input.window = Some(window_entity);
        input.cursor = None;
        input.grab = None;
        input.focused = window.focused;
        input.dpi = f64::from(window.scale_factor());
        cancel(&mut buttons);
    }
    let shape = (
        window.physical_size(),
        window.scale_factor().to_bits(),
        geometry.scale.0.to_bits(),
    );
    if input.shape.is_some_and(|previous| previous != shape) {
        cancel(&mut buttons);
        input.grab = Some(Grab::Cancelled);
    }
    input.shape = Some(shape);
    for event in events.read() {
        match event {
            WindowEvent::CursorMoved(event) if event.window == window_entity => {
                input.cursor = Some((event.position.as_dvec2() * input.dpi).as_vec2());
            }
            WindowEvent::CursorLeft(event) if event.window == window_entity => input.cursor = None,
            WindowEvent::WindowFocused(event) if event.window == window_entity => {
                input.focused = event.focused;
                if !event.focused {
                    cancel(&mut buttons);
                    input.grab = Some(Grab::Cancelled);
                }
            }
            WindowEvent::WindowScaleFactorChanged(event) if event.window == window_entity => {
                input.dpi = event.scale_factor;
            }
            WindowEvent::MouseButtonInput(event)
                if event.window == window_entity && event.button == MouseButton::Left =>
            {
                // Check rendered target/layout readiness only at an input edge.
                // Idle frames and cursor motion never scan the full UI stack.
                let ready = input.focused && geometry.ready(window_entity, window);
                if !ready {
                    cancel(&mut buttons);
                    input.grab = Some(Grab::Cancelled);
                }
                let cursor = ready.then_some(input.cursor).flatten().filter(|point| {
                    point.is_finite()
                        && point.cmpge(Vec2::ZERO).all()
                        && point.cmplt(window.physical_size().as_vec2()).all()
                });
                if event.state == ButtonState::Pressed {
                    input.press(window_entity, cursor, &geometry, &mut buttons);
                } else {
                    input.release(window_entity, cursor, &geometry, &mut buttons);
                }
            }
            _ => {}
        }
    }
    // Programmatic monitor-scale restoration can precede the next OS message.
    input.dpi = f64::from(window.scale_factor());
}

fn same_list(grab: &Grab, action: &Action) -> bool {
    match (grab, action) {
        (Grab::Combo(Dropdown::Faction(owner)), Action::ChooseFaction { slot, .. })
        | (Grab::Combo(Dropdown::Player(owner)), Action::ChooseOpponent { slot, .. })
        | (Grab::Combo(Dropdown::Team(owner)), Action::ChooseTeam { slot, .. })
        | (Grab::Combo(Dropdown::Color(owner)), Action::ChooseColor { slot, .. }) => owner == slot,
        (Grab::Combo(Dropdown::StartingCash), Action::ChooseStartingCash(_)) => true,
        _ => false,
    }
}

fn cancel(buttons: &mut Query<(Entity, &mut ReleaseButton)>) {
    for (_, mut button) in buttons.iter_mut() {
        button.armed = false;
    }
}

#[cfg(test)]
pub(super) mod tests;

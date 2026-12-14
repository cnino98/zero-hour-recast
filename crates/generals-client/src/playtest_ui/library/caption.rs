//! Reproduce the authored caption colors used by `W3DPushButton::drawButtonText`.
use super::DisabledButton;
use crate::playtest_ui::Action;
use bevy::{prelude::*, window::PrimaryWindow};

#[derive(Component)]
pub(super) struct Caption {
    parent: Entity,
    states: [[Color; 2]; 3],
}

pub(in crate::playtest_ui) fn attach(
    commands: &mut Commands,
    parent: Entity,
    states: [[Color; 2]; 3],
) {
    commands.queue(move |world: &mut World| {
        let children = world
            .get::<Children>(parent)
            .map(|children| children.iter().collect::<Vec<_>>())
            .unwrap_or_default();
        for child in children {
            if world.get::<Text>(child).is_some() && world.get::<Caption>(child).is_none() {
                world
                    .entity_mut(child)
                    .insert((Caption { parent, states }, TextShadow::default()));
            }
        }
    });
}

pub(super) fn update(
    window: Single<&Window, With<PrimaryWindow>>,
    parents: Query<(&Interaction, Has<DisabledButton>, Option<&Action>)>,
    maps: Option<Res<crate::content::map_selection::MapSelection>>,
    battle: Option<Res<crate::playtest::Match>>,
    mut captions: Query<(&Caption, &mut TextColor, &mut TextShadow)>,
) {
    // DisplayString::draw defaults to (1,1) in physical display coordinates.
    let offset = Vec2::splat(window.into_inner().scale_factor().recip());
    let maps = maps.map(Res::into_inner);
    let battle = battle.map(Res::into_inner);
    for (caption, mut color, mut shadow) in &mut captions {
        let Ok((interaction, disabled, action)) = parents.get(caption.parent) else {
            continue;
        };
        // Match the pushbutton artwork: modal ownership removes the action but
        // retains the enabled rendering, while disabled wins over mouse hilite.
        let state = if disabled
            || action
                .is_some_and(|action| crate::playtest_ui::map_button_disabled(action, maps, battle))
        {
            2
        } else {
            usize::from(action.is_some() && *interaction != Interaction::None)
        };
        let [foreground, border] = caption.states[state];
        color.set_if_neq(TextColor(foreground));
        shadow.set_if_neq(TextShadow {
            offset,
            color: border,
        });
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/library/caption_tests.rs"
    ));
}

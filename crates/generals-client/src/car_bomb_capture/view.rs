use super::Check;
use crate::{
    capture_framing::AircraftFrame,
    control_bar::UiData,
    particles::ParticleInspection,
    playtest::Match,
    playtest_ui::{Action, PromotionIcon, selected_command},
    skirmish_verification::require,
    source_audio::FiringAudioInspection,
};
use bevy::{prelude::*, ui_render::ui_material::MaterialNode};
use std::error::Error;

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct View<'w, 's> {
    pub(super) clock: Res<'w, Time<Real>>,
    pub(super) frame: AircraftFrame<'w, 's>,
    pub(super) audio: FiringAudioInspection<'w, 's>,
    pub(super) source_audio: Res<'w, crate::source_audio::SourceAudio>,
    particles: ParticleInspection<'w, 's>,
    data: Res<'w, UiData>,
    buttons: Query<
        'w,
        's,
        (
            &'static Action,
            &'static ComputedNode,
            &'static MaterialNode<PromotionIcon>,
        ),
    >,
    icons: Res<'w, Assets<PromotionIcon>>,
}

impl View<'_, '_> {
    pub(super) fn controls(&self, battle: &Match) -> Result<bool, Box<dyn Error>> {
        for (slot, name) in [
            (11, "Command_AttackMove"),
            (13, "Command_Guard"),
            (14, "Command_Stop"),
        ] {
            let command = selected_command(battle, &self.data, slot)
                .ok_or("converted truck original command missing")?;
            require(
                command.name == name,
                "converted truck changed original command set",
            )?;
            let expected = self.data.icon(&command.image);
            if !self.buttons.iter().any(|(action, node, material)| {
                matches!(action, Action::Slot(index) if *index == slot)
                    && node.size().min_element() > 0.0
                    && self.icons.get(&material.0).is_some_and(|icon| {
                        icon.image == expected.image && icon.uv_rect == expected.uv_rect
                    })
            }) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn explosion(
        &self,
        battle: &Match,
        check: &Check,
    ) -> Result<Option<usize>, Box<dyn Error>> {
        let game = &battle.simulation;
        let frame = check.death.ok_or("car explosion frame missing")?;
        let debris = &game.entities[check.debris_start..];
        let hull = debris
            .iter()
            .position(|actor| {
                actor
                    .physical_model()
                    .is_some_and(|model| model.eq_ignore_ascii_case("CVCarHulk"))
            })
            .map(|index| index + check.debris_start)
            .ok_or("source SUICIDED OCL_BurnedCarHull absent")?;
        let mut visible_fragment = false;
        for number in 1..=14 {
            let name = format!("CVGeneric_X{number:02}");
            let id = debris
                .iter()
                .position(|actor| {
                    actor
                        .physical_model()
                        .is_some_and(|model| model.eq_ignore_ascii_case(&name))
                })
                .map(|index| index + check.debris_start)
                .ok_or_else(|| format!("source OCL_GenericCarExplode debris {name} absent"))?;
            visible_fragment |=
                self.frame.visible(battle, id)? && self.frame.physical_pose(battle, id)?;
        }
        Ok((visible_fragment
            && self.frame.visible(battle, hull)?
            && self.frame.physical_pose(battle, hull)?
            && self
                .particles
                .actor_fx("FX_GenericCarExplode", frame, battle.generation)?)
        .then_some(hull))
    }
}

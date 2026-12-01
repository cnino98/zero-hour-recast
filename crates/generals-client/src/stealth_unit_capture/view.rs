use super::{Animation, Check, Control, Error, Match, SystemParam, require};
use crate::{
    control_bar::{CommandAction, UiData},
    model_animation::{AnimatedPart, Animations, Players},
    playtest_ui::{Action, PromotionIcon, selected_command},
    playtest_view::UnitVisual,
    source_material::SourceMaterial,
    stealth_view::HeatPart,
};
use bevy::{prelude::*, ui_render::ui_material::MaterialNode};

#[derive(SystemParam)]
pub(super) struct View<'w, 's> {
    data: Res<'w, UiData>,
    framing: crate::capture_framing::AircraftFrame<'w, 's>,
    icons: Res<'w, Assets<PromotionIcon>>,
    buttons: Query<
        'w,
        's,
        (
            &'static Action,
            &'static ComputedNode,
            &'static MaterialNode<PromotionIcon>,
        ),
    >,
    roots: Query<'w, 's, (&'static UnitVisual, &'static Players, &'static Children)>,
    parts: Query<
        'w,
        's,
        (
            &'static AnimatedPart,
            &'static ViewVisibility,
            &'static MeshMaterial3d<SourceMaterial>,
        ),
    >,
    heat: Query<
        'w,
        's,
        (
            &'static ViewVisibility,
            &'static MeshMaterial3d<SourceMaterial>,
        ),
        With<HeatPart>,
    >,
    materials: Res<'w, Assets<SourceMaterial>>,
    animations: Res<'w, Animations>,
}

impl View<'_, '_> {
    pub(super) fn progress(
        self,
        check: &mut Check,
        control: &mut Control,
    ) -> Result<(), Box<dyn Error>> {
        if check.scout {
            super::scout::progress(check, &self, control)
        } else {
            super::pathfinder::progress(check, &self, control)
        }
    }

    pub(super) fn command(
        &self,
        battle: &Match,
        slot: usize,
    ) -> Result<CommandAction, Box<dyn Error>> {
        let command =
            selected_command(battle, &self.data, slot).ok_or("original command slot missing")?;
        let expected = self.data.icon(&command.image);
        require(
            self.buttons.iter().any(|(action, node, material)| {
                matches!(action, Action::Slot(index) if *index == slot)
                    && node.size().min_element() > 0.0
                    && self.icons.get(&material.0).is_some_and(|icon| {
                        icon.image == expected.image && icon.uv_rect == expected.uv_rect
                    })
            }),
            "original command icon is not painted",
        )?;
        Ok(command.action)
    }

    pub(super) fn focus_aircraft(
        &self,
        camera: &mut crate::playtest::CameraRig,
        position: [f32; 3],
    ) {
        self.framing.focus(camera, position);
    }

    pub(super) fn fit_detection(
        &self,
        battle: &Match,
        child: usize,
        target: usize,
        camera: &mut crate::playtest::CameraRig,
    ) -> Result<bool, Box<dyn Error>> {
        let (Some(viewport), Some(scout), Some(target)) = (
            self.framing.uncovered_viewport(),
            self.framing.source_body_projection(battle, child)?,
            // Idle Lotus parks SATCOM ~1500 source units below terrain through
            // BONE_COMSAT. Fit her real skin body; keep that authored gear pose.
            self.framing.source_mesh_projection(
                battle,
                target,
                &self.animations,
                "NIHERO_SKN.NIHERO_SKIN",
            )?,
        ) else {
            return Ok(false);
        };
        fit_detection_bounds(camera, viewport, scout, target)
    }

    pub(super) fn scout_state(&self, battle: &Match, child: usize, target: usize) -> String {
        let frame = self
            .framing
            .visibility_diagnostic(battle, child)
            .unwrap_or_else(|error| error.to_string());
        format!(
            "Scout {frame}, target_position={:?} target_detected={} heat_visible={}",
            battle.simulation.object_position(target),
            battle.simulation.entities[target].detected(),
            self.detected(battle, target)
        )
    }

    pub(super) fn framed_aircraft(
        &self,
        battle: &Match,
        id: usize,
    ) -> Result<bool, Box<dyn Error>> {
        self.framing.visible(battle, id)
    }

    pub(super) fn visible(&self, battle: &Match, id: usize, cloaked: bool) -> bool {
        self.children(battle, id).is_some_and(|children| {
            children.iter().any(|child| {
                self.parts.get(child).is_ok_and(|(_, visible, material)| {
                    visible.get()
                        && self.materials.get(&material.0).is_some_and(|material| {
                            let opacity = material.parameters.opacity;
                            opacity.is_finite()
                                && opacity > 0.0
                                && (!cloaked
                                    || (opacity < 1.0 && material.alpha_mode == AlphaMode::Blend))
                        })
                })
            })
        })
    }

    pub(super) fn detected(&self, battle: &Match, id: usize) -> bool {
        self.children(battle, id).is_some_and(|children| {
            children.iter().any(|child| {
                self.heat.get(child).is_ok_and(|(visible, material)| {
                    visible.get()
                        && self.materials.get(&material.0).is_some_and(|material| {
                            material.alpha_mode == AlphaMode::Add
                                && material.parameters.emissive.max_element() > 0.0
                        })
                })
            })
        })
    }

    fn children(&self, battle: &Match, id: usize) -> Option<&Children> {
        self.roots.iter().find_map(|(visual, _, children)| {
            (visual.index == id && visual.generation == battle.generation).then_some(children)
        })
    }

    pub(super) fn animation(
        &self,
        battle: &Match,
        id: usize,
        clip: &str,
        state: &mut Animation,
    ) -> Result<(), Box<dyn Error>> {
        let Some((_, players, _)) = self
            .roots
            .iter()
            .find(|(visual, _, _)| visual.index == id && visual.generation == battle.generation)
        else {
            return Ok(());
        };
        for sample in self
            .animations
            .inspect(players, battle.simulation.entities[id].type_index)?
        {
            if sample.clip == clip {
                state.advanced |= state
                    .previous
                    .is_some_and(|frame| frame.to_bits() != sample.frame.to_bits());
                state.previous = Some(sample.frame);
            }
        }
        Ok(())
    }
}

fn fit_detection_bounds(
    camera: &mut crate::playtest::CameraRig,
    viewport: Rect,
    scout: Rect,
    target: Rect,
) -> Result<bool, Box<dyn Error>> {
    let bounds = Rect {
        min: scout.min.min(target.min),
        max: scout.max.max(target.max),
    };
    let margin = Vec2::splat(12.0);
    if bounds.min.cmpge(viewport.min + margin).all()
        && bounds.max.cmple(viewport.max - margin).all()
    {
        require(
            scout.size().cmpge(Vec2::new(16.0, 12.0)).all(),
            &format!(
                "Scout body too small in normal source view: viewport={viewport:?} scout={scout:?} target={target:?}"
            ),
        )?;
        return Ok(true);
    }
    let center = viewport.center();
    // One pixel of fitting clearance avoids an asymptotic rounded edge. The
    // accepted margins remain 12px, with the original 16×12px body requirement.
    let half = viewport.size() * 0.5 - Vec2::splat(13.0);
    require(
        half.cmpgt(Vec2::ZERO).all(),
        "Scout viewport cannot hold source body margins",
    )?;
    let ratio = ((center - bounds.min) / half)
        .max((bounds.max - center) / half)
        .max_element()
        .max(1.0);
    let next =
        (camera.distance * ratio).clamp(camera.settings.min_height, camera.settings.max_height);
    require(
        next > camera.distance,
        &format!(
            "Scout pair cannot fit within normal source zoom: distance={} maximum={} viewport={viewport:?} scout={scout:?} target={target:?}",
            camera.distance, camera.settings.max_height
        ),
    )?;
    camera.distance = next;
    Ok(false)
}

#[cfg(test)]
mod framing_tests {
    use super::*;

    #[ignore = "requires original game installation"]
    #[test]
    fn recorded_scout_crop_dollies_within_source_limits_without_relaxing_pixel_gates() {
        use generals_assets::virtual_assets::VirtualAssets;
        let root = generals_assets::game_root().unwrap();
        let assets = VirtualAssets::for_zero_hour(
            root.join("GameData/Command and Conquer Generals"),
            root.join("GameData/Command and Conquer Generals Zero Hour"),
        )
        .unwrap();
        let settings = crate::world_data::camera_settings(&assets, &root).unwrap();
        let minimum = settings.min_height;
        let original = [
            settings.min_height,
            settings.max_height,
            settings.pitch,
            settings.yaw,
        ]
        .map(f32::to_bits);
        let mut camera = crate::playtest::CameraRig {
            focus: Vec2::ZERO,
            distance: minimum,
            generation: 1,
            settings,
        };
        // Actual failed native Scout body: opaque/submitted, ample size, but x4<12.
        let viewport = Rect::new(0.0, 0.0, 640.0, 272.0);
        let scout = Rect::new(4.112_262_7, 57.139_645, 52.859_27, 84.597_15);
        let target = Rect::new(590.0, 170.0, 610.0, 205.0);
        assert!(!fit_detection_bounds(&mut camera, viewport, scout, target).unwrap());
        assert!(camera.distance > minimum && camera.distance <= camera.settings.max_height);
        assert_eq!(
            [
                camera.settings.min_height,
                camera.settings.max_height,
                camera.settings.pitch,
                camera.settings.yaw
            ]
            .map(f32::to_bits),
            original
        );
        camera.distance = camera.settings.max_height;
        assert!(fit_detection_bounds(&mut camera, viewport, scout, target).is_err());
        let framed = Rect::new(13.0, 57.0, 62.0, 85.0);
        assert!(fit_detection_bounds(&mut camera, viewport, framed, target).unwrap());
        let tiny = Rect::new(13.0, 57.0, 28.0, 68.0);
        assert!(fit_detection_bounds(&mut camera, viewport, tiny, target).is_err());
    }
}

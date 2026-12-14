//! Paid original USA air support exercised through the command bar.
mod view;

use crate::{
    control_bar::UiData,
    input::{self, CommandMode, Mouse},
    playtest::{CameraRig, Match},
    playtest_ui::{dispatch_command, selected_command},
    playtest_view::Capture,
    validation::skirmish_verification::require,
    world::terrain::Terrain,
};
use bevy::{ecs::system::SystemParam, mesh::VertexAttributeValues, prelude::*};
use generals_sim::skirmish::Skirmish;
use std::error::Error;

#[derive(Clone, Copy)]
pub enum Kind {
    A10,
    Paradrop,
    Daisy,
    Moab,
    Leaflet,
    Spectre,
}

struct Source {
    #[cfg(local_validation)]
    rank: u32,
    #[cfg(local_validation)]
    science: &'static [&'static str],
    power: &'static str,
    #[cfg(local_validation)]
    aircraft: &'static str,
    #[cfg(local_validation)]
    payload: &'static str,
    particle: Option<&'static str>,
}

impl Kind {
    const fn source(self) -> Source {
        match self {
            Self::A10 => Source {
                #[cfg(local_validation)]
                rank: 3,
                #[cfg(local_validation)]
                science: &[
                    "SCIENCE_A10ThunderboltMissileStrike1",
                    "SCIENCE_A10ThunderboltMissileStrike2",
                    "SCIENCE_A10ThunderboltMissileStrike3",
                ],
                power: "SuperweaponA10ThunderboltMissileStrike",
                #[cfg(local_validation)]
                aircraft: "AmericaJetA10Thunderbolt",
                #[cfg(local_validation)]
                payload: "A10ThunderboltMissile",
                particle: Some("CarpetBombExplosion"),
            },
            Self::Paradrop => Source {
                #[cfg(local_validation)]
                rank: 3,
                #[cfg(local_validation)]
                science: &[
                    "SCIENCE_Paradrop1",
                    "SCIENCE_Paradrop2",
                    "SCIENCE_Paradrop3",
                ],
                power: "SuperweaponParadropAmerica",
                #[cfg(local_validation)]
                aircraft: "AmericaJetCargoPlane",
                #[cfg(local_validation)]
                payload: "AmericaParachute",
                particle: None,
            },
            Self::Daisy => Source {
                #[cfg(local_validation)]
                rank: 5,
                #[cfg(local_validation)]
                science: &["SCIENCE_DaisyCutter"],
                power: "SuperweaponDaisyCutter",
                #[cfg(local_validation)]
                aircraft: "AmericaJetB52",
                #[cfg(local_validation)]
                payload: "DaisyCutterBomb",
                particle: Some("DaisyFlameShockwave"),
            },
            Self::Moab => Source {
                #[cfg(local_validation)]
                rank: 5,
                #[cfg(local_validation)]
                science: &["SCIENCE_DaisyCutter"],
                power: "SuperweaponDaisyCutter",
                #[cfg(local_validation)]
                aircraft: "AmericaJetB3",
                #[cfg(local_validation)]
                payload: "MOAB",
                particle: Some("MOABExplosionArms"),
            },
            Self::Leaflet => Source {
                #[cfg(local_validation)]
                rank: 5,
                #[cfg(local_validation)]
                science: &["SCIENCE_LeafletDrop"],
                power: "SuperweaponLeafletDrop",
                #[cfg(local_validation)]
                aircraft: "AmericaJetB52",
                #[cfg(local_validation)]
                payload: "LeafletContainer",
                particle: Some("LeafletParticles1"),
            },
            Self::Spectre => Source {
                #[cfg(local_validation)]
                rank: 5,
                #[cfg(local_validation)]
                science: &["SCIENCE_SpectreGunshipSolo"],
                power: "SuperweaponSpectreGunship",
                #[cfg(local_validation)]
                aircraft: "AmericaJetSpectreGunship",
                #[cfg(local_validation)]
                payload: "SpectreHowitzerShell",
                particle: Some("SpectreHowitzerExplosionCloud"),
            },
        }
    }

    const fn images(self) -> [&'static str; 4] {
        match self {
            Self::A10 => [
                "power-a10-ready.png",
                "power-a10-approach.png",
                "power-a10-payload.png",
                "power-a10-effect.png",
            ],
            Self::Paradrop => [
                "power-paradrop-ready.png",
                "power-paradrop-approach.png",
                "power-paradrop-payload.png",
                "power-paradrop-effect.png",
            ],
            Self::Daisy => [
                "power-daisy-ready.png",
                "power-daisy-approach.png",
                "power-daisy-payload.png",
                "power-daisy-effect.png",
            ],
            Self::Moab => [
                "power-moab-ready.png",
                "power-moab-approach.png",
                "power-moab-payload.png",
                "power-moab-effect.png",
            ],
            Self::Leaflet => [
                "power-leaflet-ready.png",
                "power-leaflet-approach.png",
                "power-leaflet-payload.png",
                "power-leaflet-effect.png",
            ],
            Self::Spectre => [
                "power-spectre-ready.png",
                "power-spectre-approach.png",
                "power-spectre-payload.png",
                "power-spectre-effect.png",
            ],
        }
    }
}

#[derive(Resource)]
pub struct Check {
    kind: Kind,
    source: Source,
    provider: usize,
    target: [f32; 3],
    leaflet_victim: Option<usize>,
    aircraft: usize,
    payload: usize,
    ranger: usize,
    first_created: usize,
    phase: Phase,
    framed: Option<Phase>,
    started: Option<f64>,
    issued: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Ready,
    Approach,
    Payload,
    Effect,
    Cleared,
    Finished,
}

impl Phase {
    const fn next(self) -> Self {
        match self {
            Self::Ready => Self::Approach,
            Self::Approach => Self::Payload,
            Self::Payload => Self::Effect,
            Self::Effect => Self::Cleared,
            Self::Cleared | Self::Finished => Self::Finished,
        }
    }

    const fn intermediate(self) -> Option<usize> {
        match self {
            Self::Ready => Some(0),
            Self::Approach => Some(1),
            Self::Payload => Some(2),
            Self::Effect => Some(3),
            Self::Cleared | Self::Finished => None,
        }
    }
}

impl Check {
    fn spawned<'a>(
        &self,
        game: &'a Skirmish,
        kind: usize,
    ) -> impl Iterator<Item = usize> + use<'a> {
        game.entities
            .iter()
            .enumerate()
            .skip(self.first_created)
            .filter(move |(_, actor)| actor.owner == 0 && actor.type_index == kind)
            .map(|(id, _)| id)
    }

    fn live_actor(&self, game: &Skirmish, kind: usize) -> Option<usize> {
        self.spawned(game, kind)
            .find(|&id| game.entities[id].exists() && game.entities[id].contained_by().is_none())
    }

    fn airborne_payload(&self, game: &Skirmish) -> Option<usize> {
        self.spawned(game, self.payload).find(|&id| {
            let actor = &game.entities[id];
            actor.alive()
                && actor.contained_by().is_none()
                && game.height_above_ground(id) > 5.0
                && (!matches!(self.kind, Kind::Paradrop) || actor.parachute_opened())
        })
    }

    fn projectile<'a>(&self, game: &'a Skirmish) -> Option<&'a generals_sim::skirmish::Projectile> {
        game.projectiles.iter().find(|projectile| {
            projectile.owner == 0
                && projectile.source >= self.first_created
                && game.entities[projectile.source].type_index == self.aircraft
                && projectile
                    .object
                    .is_some_and(|id| game.entities[id].type_index == self.payload)
        })
    }

    fn landed_ranger(&self, game: &Skirmish) -> Option<usize> {
        self.spawned(game, self.ranger).find(|&id| {
            game.entities[id].alive()
                && game.entities[id].contained_by().is_none()
                && !game.entities[id].parachute_rider()
                && game.height_above_ground(id) < 2.0
        })
    }
}

#[derive(SystemParam)]
struct ProjectileGeometry<'w, 's> {
    meshes: Res<'w, Assets<Mesh>>,
    roots: Query<
        'w,
        's,
        (
            &'static crate::effects::projectile_render::ProjectileVisual,
            &'static Children,
        ),
    >,
    parts: Query<'w, 's, (&'static Mesh3d, &'static Transform)>,
}

impl ProjectileGeometry<'_, '_> {
    fn center(
        self,
        battle: &Match,
        projectile: &generals_sim::skirmish::Projectile,
    ) -> Option<[f32; 3]> {
        let Self {
            meshes,
            roots,
            parts,
        } = self;
        let meshes = meshes.into_inner();
        let (_, children) = roots.iter().find(|(visual, _)| {
            visual.generation == battle.generation && visual.id == projectile.id
        })?;
        // Camera framing runs before projectile_render updates this frame's root.
        let (position, axes) = projectile.render_transform(&battle.simulation.entities)?;
        let convert = |point: [f32; 3]| Vec3::new(point[0], point[2], -point[1]);
        let rotation = Quat::from_mat3(&Mat3::from_cols(
            convert(axes[0]),
            convert(axes[2]),
            -convert(axes[1]),
        ));
        let mut root = Transform {
            translation: convert(position) * 0.1,
            rotation,
            ..default()
        };
        if let Some(instance) = projectile
            .object
            .and_then(|id| battle.simulation.entities[id].drawable_instance_matrix())
        {
            root.translation += rotation * convert(instance.map(|row| row[3])) * 0.1;
        }
        let mut bounds: Option<(Vec3, Vec3)> = None;
        for child in children {
            let (mesh, local) = parts.get(*child).ok()?;
            let VertexAttributeValues::Float32x3(vertices) =
                meshes.get(&mesh.0)?.attribute(Mesh::ATTRIBUTE_POSITION)?
            else {
                return None;
            };
            for vertex in vertices {
                let point = root.transform_point(local.transform_point(Vec3::from_array(*vertex)));
                let (minimum, maximum) = bounds.get_or_insert((point, point));
                *minimum = minimum.min(point);
                *maximum = maximum.max(point);
            }
        }
        let (minimum, maximum) = bounds?;
        let center = Vec3::from_array(std::array::from_fn(|axis| {
            f32::midpoint(minimum[axis], maximum[axis])
        })) * 10.0;
        Some([center.x, -center.z, center.y])
    }
}

fn frame(
    check: ResMut<Check>,
    capture: Res<Capture>,
    battle: Res<Match>,
    terrain: Res<Terrain>,
    mut camera: ResMut<CameraRig>,
    geometry: ProjectileGeometry,
) {
    let capture = capture.into_inner();
    if !capture.ready_for_scenario() {
        return;
    }
    let check = check.into_inner();
    let battle = battle.into_inner();
    let terrain = terrain.into_inner();
    let game = &battle.simulation;
    let actor = match check.phase {
        Phase::Ready => Some(check.provider),
        Phase::Approach => check.live_actor(game, check.aircraft),
        Phase::Payload => check.airborne_payload(game),
        Phase::Effect if matches!(check.kind, Kind::Paradrop) => check.landed_ranger(game),
        Phase::Effect if matches!(check.kind, Kind::Leaflet) => check.leaflet_victim,
        _ => None,
    };
    let point = if matches!(check.kind, Kind::A10 | Kind::Spectre) && check.phase == Phase::Payload
    {
        check.projectile(game).and_then(|projectile| {
            if matches!(check.kind, Kind::Spectre) {
                // The original shell's hierarchy places its long mesh ahead of the logic origin.
                geometry.center(battle, projectile)
            } else {
                projectile
                    .render_transform(&game.entities)
                    .map(|(position, _)| position)
            }
        })
    } else {
        actor.map(|id| game.object_position(id))
    };
    camera.distance = match check.phase {
        Phase::Payload if matches!(check.kind, Kind::A10) => camera.settings.min_height,
        Phase::Effect if matches!(check.kind, Kind::Paradrop) => camera.settings.min_height,
        // The cargo and bomber wingspans need the stock wide view while
        // tracking their preferred flight height. Keep the smaller A-10 close.
        Phase::Approach if matches!(check.kind, Kind::A10) => {
            (camera.settings.min_height * 1.5).min(camera.settings.max_height)
        }
        _ => camera.settings.max_height,
    };
    crate::validation::capture_framing::focus_on(
        &mut camera,
        terrain,
        point.unwrap_or(check.target),
    );
    check.framed = Some(check.phase);
}

fn issue(
    check: &mut Check,
    battle: &mut Match,
    ui: &UiData,
    mouse: &mut Mouse,
) -> Result<(), Box<dyn Error>> {
    let action = (1..=14)
        .filter_map(|slot| selected_command(battle, ui, slot))
        .find(|command| command.action.power() == Some(check.source.power))
        .ok_or("original USA air support button missing")?
        .action;
    dispatch_command(battle, mouse, action);
    require(
        matches!(mouse.pending_command, CommandMode::Power { caster, name, .. }
            if caster == check.provider && name == check.source.power),
        "original USA air support button did not enter targeting mode",
    )?;
    input::targeted_order(
        battle,
        mouse,
        Vec2::from_array([check.target[0], check.target[1]]),
        None,
    );
    require(
        matches!(mouse.pending_command, CommandMode::Normal),
        "original USA air support target was rejected",
    )?;
    check.issued = true;
    Ok(())
}

fn register(app: &mut App, check: Check) {
    app.insert_resource(check);
    app.add_systems(
        Update,
        frame
            .after(crate::playtest::camera_controls)
            .before(crate::playtest::update_camera),
    );
    app.add_systems(
        PostUpdate,
        view::inspect
            .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
            .after(bevy::ui::UiSystems::PostLayout),
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/air_support_setup.rs"
));

#[cfg(test)]
mod tests {
    #[cfg(local_validation)]
    use super::*;

    #[test]
    fn actual_air_support_camera_initializes_without_resource_conflicts() {
        use super::{Check, Kind, Phase, register};
        use bevy::{
            ecs::schedule::{ScheduleLabel, Schedules},
            prelude::*,
        };
        for kind in [
            Kind::A10,
            Kind::Paradrop,
            Kind::Daisy,
            Kind::Moab,
            Kind::Leaflet,
            Kind::Spectre,
        ] {
            let mut app = App::new();
            register(
                &mut app,
                Check {
                    kind,
                    source: kind.source(),
                    provider: 0,
                    target: [0.0; 3],
                    leaflet_victim: None,
                    aircraft: 0,
                    payload: 0,
                    ranger: 0,
                    first_created: 0,
                    phase: Phase::Ready,
                    framed: None,
                    started: None,
                    issued: false,
                },
            );
            let world = app.world_mut();
            let mut schedules = world.remove_resource::<Schedules>().unwrap();
            for label in [Update.intern(), PostUpdate.intern()] {
                let schedule = schedules.get_mut(label).unwrap();
                schedule.initialize(world).unwrap();
                assert_eq!(schedule.systems().unwrap().count(), 1);
            }
        }
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/air_support_capture/installed_earned_rank_spectre_target_reaches_clear_original_map_ground_as_paid_enemy_dozer.rs"
    ));
}

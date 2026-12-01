//! Authored custom-map water actions, ordinary movement and rendered shoreline proof.
mod view;
use crate::{
    capture_framing,
    playtest::{CameraRig, Match},
    playtest_view::Capture,
    terrain::Terrain,
};
use bevy::prelude::*;
use generals_assets::map::MapObject;
use std::error::Error;

pub(super) const MAP: &str = "user-maps/p04 water fixture/p04 water fixture.map";
#[derive(Resource)]
pub(super) struct Scene {
    goal: [f32; 2],
}
impl Scene {
    pub(super) fn load(objects: &[MapObject]) -> Result<Self, Box<dyn Error>> {
        let waypoint = |name| {
            objects
                .iter()
                .find(|object| object.waypoint_name() == Some(name))
                .map(|object| object.position)
                .ok_or("authored water capture waypoint missing")
        };
        let goal = waypoint("P04WaterGoal")?;
        Ok(Self {
            goal: [goal[0], goal[1]],
        })
    }
}

enum Phase {
    Approach,
    Before,
    ResumeRise,
    Rising,
    High,
    ResumeFall,
    Falling,
    Low,
    Done,
}
#[derive(Resource)]
struct Check {
    mover: usize,
    victim: usize,
    phase: Phase,
    health: f32,
    sample: Option<view::Sample>,
    started: Option<f64>,
    recorded_rise: bool,
    move_goal: Option<[u32; 3]>,
}

pub(super) fn prepare(app: &mut App, battle: &Match) -> Result<(), Box<dyn Error>> {
    let game = &battle.simulation;
    let mover = game
        .named_map_object("P04WaterMover")
        .ok_or("authored water mover missing")?;
    let victim = game
        .named_map_object("P04WaterVictim")
        .ok_or("authored water victim missing")?;
    let observer = game
        .named_map_object("P04WaterObserver")
        .ok_or("authored shoreline observer missing")?;
    if game.entities[mover].owner != 0 || game.entities[observer].owner != 0 {
        return Err("water fixture must use ordinary human-owned vision and movement".into());
    }
    app.insert_resource(Check {
        mover,
        victim,
        phase: Phase::Approach,
        health: game.entities[victim].health,
        sample: None,
        started: None,
        recorded_rise: false,
        move_goal: None,
    });
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    Ok(())
}

pub(super) fn register(app: &mut App) {
    app.add_systems(PreUpdate, advance);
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

fn level(battle: &Match) -> Result<i32, &'static str> {
    battle
        .simulation
        .water_polygons()
        .iter()
        .find(|polygon| polygon.name() == "Default Water")
        .and_then(|polygon| polygon.points().first())
        .map(|point| point[2])
        .ok_or("original Default Water polygon missing")
}

fn advance(
    mut check: ResMut<Check>,
    scene: Res<Scene>,
    mut battle: ResMut<Match>,
    clock: Res<Time<Real>>,
    mut time: ResMut<Time<Virtual>>,
    capture: Res<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    let scene = scene.into_inner();
    let clock = clock.into_inner();
    let capture = capture.into_inner();
    if matches!(check.phase, Phase::Done) {
        return;
    }
    if clock.elapsed_secs_f64()
        - *check
            .started
            .get_or_insert_with(|| clock.elapsed_secs_f64())
        > 180.0
    {
        error!(
            "P04 water capture timed out at frame {}",
            battle.simulation.tick
        );
        exit.write(AppExit::error());
        check.phase = Phase::Done;
        return;
    }
    if let Err(error) = progress(&mut check, scene, &mut battle, &mut time, capture) {
        error!("P04 water capture: {error}");
        exit.write(AppExit::error());
        check.phase = Phase::Done;
    }
}

fn progress(
    check: &mut Check,
    scene: &Scene,
    battle: &mut Match,
    time: &mut Time<Virtual>,
    capture: &Capture,
) -> Result<(), Box<dyn Error>> {
    if check.move_goal.is_some_and(|goal| {
        battle.simulation.entities[check.mover]
            .ai_goal_position()
            .map(f32::to_bits)
            != goal
    }) {
        return Err("water transition changed the accepted adjusted move goal".into());
    }
    match check.phase {
        Phase::Approach if battle.simulation.tick >= 110 => {
            if level(battle)? != 7 {
                return Err("water action ran before initial native capture".into());
            }
            time.pause();
            check.phase = Phase::Before;
        }
        Phase::ResumeRise if capture.ready_for_scenario() => {
            battle.simulation.move_to(check.mover, scene.goal)?;
            let actor = &battle.simulation.entities[check.mover];
            // Direct-object move_to applies native adjustDestination before
            // storing both the ordinary order and the AI machine goal.
            let goal = actor.ai_goal_position();
            if !matches!(actor.ai.order, generals_sim::skirmish::Order::Move(point) if point.map(f32::to_bits) == [goal[0], goal[1]].map(f32::to_bits))
            {
                return Err("ordinary water fixture move did not install its adjusted goal".into());
            }
            check.move_goal = Some(goal.map(f32::to_bits));
            println!(
                "P04 water ordinary move frame={} requested={:?} accepted_goal={goal:?}",
                battle.simulation.tick, scene.goal,
            );
            time.unpause();
            check.phase = Phase::Rising;
        }
        Phase::Rising => {
            if level(battle)? > 7 && !check.recorded_rise {
                let actor = &battle.simulation.entities[check.mover];
                println!(
                    "P04 water first rendered rise frame={} level={} retained_goal={:?} position={:?}",
                    battle.simulation.tick,
                    level(battle)?,
                    actor.ai_goal_position(),
                    actor.position
                );
                check.recorded_rise = true;
            }
            if battle.simulation.tick >= 150 {
                if level(battle)? != 55 {
                    return Err("authored rising-water action did not reach55".into());
                }
                let health = battle.simulation.entities[check.victim].health;
                if (check.health - health).to_bits() != 7.0_f32.to_bits() {
                    return Err(format!(
                        "native final water damage expected7, health {} -> {health}",
                        check.health
                    )
                    .into());
                }
                time.pause();
                check.phase = Phase::High;
            }
        }
        Phase::ResumeFall if capture.ready_for_scenario() => {
            time.unpause();
            check.phase = Phase::Falling;
        }
        Phase::Falling if battle.simulation.tick >= 180 && level(battle)? == 7 => {
            if (check.health - battle.simulation.entities[check.victim].health).to_bits()
                != 7.0_f32.to_bits()
            {
                return Err("falling water unexpectedly damaged the original victim".into());
            }
            time.pause();
            check.phase = Phase::Low;
        }
        _ => {}
    }
    Ok(())
}

fn frame(
    check: Res<Check>,
    battle: Res<Match>,
    terrain: Res<Terrain>,
    framing: (capture_framing::AircraftFrame, ResMut<CameraRig>),
    camera: Single<(&Camera, &GlobalTransform), With<crate::playtest_view::WorldCamera>>,
) {
    let check = check.into_inner();
    let battle = battle.into_inner();
    let terrain = terrain.into_inner();
    let camera = camera.into_inner();
    let (framing, mut rig) = framing;
    let mover = battle.simulation.object_position(check.mover);
    let victim = battle.simulation.object_position(check.victim);
    let mut focus = std::array::from_fn(|axis| (mover[axis] + victim[axis]) * 0.5);
    rig.distance = rig.settings.max_height;
    if let (Some(viewport), Some(uncovered)) = (
        camera.0.logical_viewport_rect(),
        framing.uncovered_viewport(),
    ) {
        // The native 80% camera viewport extends under the original HUD. Pan
        // the pair's midpoint onto the uncovered center without changing optics.
        let intersection = |pixel| {
            let ray = camera.0.viewport_to_world(camera.1, pixel).ok()?;
            let distance =
                ray.intersect_plane(Vec3::Y * (focus[2] * 0.1), InfinitePlane3d::new(Vec3::Y))?;
            Some(ray.get_point(distance))
        };
        if let (Some(center), Some(visible)) = (
            intersection(viewport.center()),
            intersection(uncovered.center()),
        ) {
            let offset = center - visible;
            focus[0] = offset.x.mul_add(10.0, focus[0]);
            focus[1] = offset.z.mul_add(-10.0, focus[1]);
        }
    }
    capture_framing::focus_on(&mut rig, terrain, focus);
}

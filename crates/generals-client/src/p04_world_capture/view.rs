pub(super) mod fountain;
use super::{Check, Mode, Phase, Scene, Target};
use crate::{
    capture_framing,
    playtest::Match,
    playtest_view::{Capture, UnitVisual, WorldCamera},
    source_material::SourceMaterial,
};
use bevy::{ecs::system::SystemParam, mesh::VertexAttributeValues, prelude::*};
use std::error::Error;

pub(super) struct Sample {
    poses: Vec<[u32; 16]>,
    detail: Vec<(AssetId<SourceMaterial>, [u32; 4])>,
}
type Root = (
    &'static Children,
    &'static GlobalTransform,
    Option<&'static UnitVisual>,
    Option<&'static crate::playtest_view::ghosts::NativeWorld>,
    Option<&'static crate::playtest_view::ghosts::Ghost>,
    &'static InheritedVisibility,
);
#[derive(SystemParam)]
pub(super) struct View<'w, 's> {
    battle: Res<'w, Match>,
    screen: Res<'w, crate::playtest_ui::ResultsScreen>,
    audio: crate::source_audio::FiringAudioInspection<'w, 's>,
    scorches: crate::scorch::Inspection<'w, 's>,
    scene: Res<'w, Scene>,
    framing: capture_framing::AircraftFrame<'w, 's>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<WorldCamera>>,
    roots: Query<'w, 's, Root>,
    parts: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static GlobalTransform,
            &'static InheritedVisibility,
            &'static ViewVisibility,
            &'static MeshMaterial3d<SourceMaterial>,
        ),
    >,
    source_parts: Query<'w, 's, &'static crate::sorted_view::submission::ModelSubmission>,
    meshes: Res<'w, Assets<Mesh>>,
    materials: Res<'w, Assets<SourceMaterial>>,
    capture: ResMut<'w, Capture>,
    time: ResMut<'w, Time<Virtual>>,
    exit: MessageWriter<'w, AppExit>,
}

pub(super) fn inspect(mut check: ResMut<Check>, mut view: View) {
    if view.battle.simulation.ended_at.is_some()
        || view.battle.simulation.end_game_at.is_some()
        || !view.battle.simulation.player_active(1)
        || !view.battle.simulation.player_active(2)
        || view.battle.simulation.allied(1, 2)
    {
        error!("P04 world evidence lost its ongoing ordinary opponent match");
        view.exit.write(AppExit::error());
        check.phase = Phase::Done;
        return;
    }
    if view.screen.local_defeat() {
        check.local_defeat_seen = true;
    }
    if matches!(check.phase, Phase::Observer) {
        if view.screen.local_defeat() {
            return;
        }
        if !check.local_defeat_seen || view.screen.scores() {
            return;
        }
        if matches!(check.mode, Mode::Train)
            && !super::train_capture_ready(&check.groups, view.scene.1, &view.battle.simulation)
        {
            return;
        }
        view.time.pause();
        check.focus = super::focus(&check, &view.scene, &view.battle);
        check.phase = Phase::First;
        println!(
            "P04 world observer: ordinary local defeat banner expired, two nonallied opponents active, frame {}",
            view.battle.simulation.tick
        );
        return;
    }
    if matches!(
        check.phase,
        Phase::First | Phase::Second | Phase::FountainFog | Phase::FountainClear
    ) && (view.screen.local_defeat()
        || view.screen.scores()
        || view.screen.banner(true)
        || view.screen.banner(false))
    {
        error!("Original result overlay obstructed P04 world evidence");
        view.exit.write(AppExit::error());
        check.phase = Phase::Done;
        return;
    }
    if matches!(check.phase, Phase::FountainFog | Phase::FountainClear)
        && view.capture.ready_for_scenario()
    {
        if let Err(error) = fountain::inspect(&mut check, &mut view) {
            error!("P04 Fountain fog verification: {error}");
            view.exit.write(AppExit::error());
            check.phase = Phase::Done;
        }
        return;
    }
    if !matches!(check.phase, Phase::First | Phase::Second) || !view.capture.ready_for_scenario() {
        return;
    }
    if matches!(check.phase, Phase::Second) && view.battle.simulation.tick < check.frame + 30 {
        return;
    }
    if let Err(error) = inspect_frame(&mut check, &mut view) {
        error!("P04 original world frame verification: {error}");
        view.exit.write(AppExit::error());
        check.phase = Phase::Done;
    }
}

fn inspect_frame(check: &mut Check, view: &mut View) -> Result<(), Box<dyn Error>> {
    if check.groups[check.group].image == super::ambient::IMAGE
        && !super::ambient::audible(&view.battle.simulation, &view.audio)?
    {
        return Ok(());
    }
    let Some(sample) = sample(check, view)? else {
        return Ok(());
    };
    record_sample(
        check,
        &mut view.capture,
        &mut view.time,
        view.battle.simulation.tick,
        sample,
    )
}

fn record_sample(
    check: &mut Check,
    capture: &mut Capture,
    time: &mut Time<Virtual>,
    frame: u64,
    sample: Sample,
) -> Result<(), Box<dyn Error>> {
    // FixedMain can reach the requested frame after PreUpdate's deadline check.
    // Freeze the accepted sample before changing phase or requesting its image.
    time.pause();
    let paired = matches!(check.mode, Mode::Train)
        || check.group == 0 && !matches!(check.mode, Mode::Crates);
    if paired && matches!(check.phase, Phase::First) {
        check.sample = Some(sample);
        check.frame = frame;
        capture.intermediate(match check.mode {
            Mode::Train => super::TRAIN_IMAGES[check.group][0],
            Mode::Float => "p04-boat-before.png",
            Mode::Fountain => "p04-fountain-before.png",
            Mode::Crates | Mode::Water | Mode::Fire => unreachable!(),
        });
        check.phase = Phase::Resume;
        return Ok(());
    }
    if paired {
        let before = check
            .sample
            .as_ref()
            .ok_or("world pair has no prior rendered sample")?;
        match check.mode {
            Mode::Train | Mode::Float => {
                if before.poses.len() != sample.poses.len()
                    || before.poses.iter().zip(&sample.poses).any(|(a, b)| a == b)
                {
                    return Err("native world object matrices did not all change between rendered timestamps".into());
                }
            }
            Mode::Fountain => {
                if !sample.detail.iter().any(|(material, offset)| {
                    before
                        .detail
                        .iter()
                        .any(|(old, value)| old == material && value != offset)
                }) {
                    return Err("visible original fountain detail mapper did not scroll".into());
                }
            }
            Mode::Crates | Mode::Water | Mode::Fire => {}
        }
    }
    println!(
        "P04 world visible group {} frame {} roots={} detail_mappers={:?}",
        check.group,
        frame,
        sample.poses.len(),
        sample.detail
    );
    if check.group + 1 == check.groups.len() {
        capture.finish_scenario();
        check.phase = Phase::Done;
    } else {
        capture.intermediate(check.groups[check.group].image);
        check.phase = Phase::Next;
    }
    Ok(())
}

fn sample(check: &Check, view: &View) -> Result<Option<Sample>, Box<dyn Error>> {
    let Some(viewport) = view.framing.uncovered_viewport() else {
        return Ok(None);
    };
    let mut sample = Sample {
        poses: Vec::new(),
        detail: Vec::new(),
    };
    let game = &view.battle.simulation;
    for target in &check.groups[check.group].targets {
        if let Target::Scorch(index) = target {
            if !placed_scorch_visible(view, viewport, *index)? {
                return Ok(None);
            }
            continue;
        }
        if let Target::Actor(id) = target {
            if !game.entities[*id].exists() {
                return Err("original world target was deleted before capture".into());
            }
            if !matches!(
                game.visibility_status(0, *id),
                generals_sim::skirmish::visibility::Status::Clear
            ) {
                return Err(
                    "ordinary defeated observer did not reveal original world target".into(),
                );
            }
        }
        let mut found = false;
        for (children, transform, visual, _, _, _) in &view.roots {
            let matches = match *target {
                Target::Actor(id) => visual.is_some_and(|visual| {
                    visual.index == id && visual.generation == view.battle.generation
                }),
                Target::Scorch(_) => unreachable!("static atlas geometry inspected separately"),
                Target::Placed(index) => {
                    let p = view.scene.0[index].position;
                    let expected = Vec3::new(p[0] * 0.1, p[2] * 0.1, -p[1] * 0.1);
                    visual.is_none() && transform.translation().distance_squared(expected) < 0.0001
                }
            };
            if !matches {
                continue;
            }
            if !visible_parts(children, view, viewport, &mut sample)? {
                return Ok(None);
            }
            sample
                .poses
                .push(transform.to_matrix().to_cols_array().map(f32::to_bits));
            found = true;
        }
        if !found {
            return Ok(None);
        }
    }
    if matches!(check.mode, Mode::Fountain) && check.group == 1 {
        let zero_health = check.groups[1].targets.iter().any(|target| matches!(target,
            Target::Actor(id) if game.entities[*id].health == 0.0 && game.entities[*id].is_effectively_dead() && game.entities[*id].has_drawable()));
        if !zero_health {
            return Err("original zero-health statue lost its effectively-dead constructor state or native drawable".into());
        }
    }
    Ok(Some(sample))
}

fn placed_scorch_visible(
    view: &View,
    viewport: Rect,
    index: usize,
) -> Result<bool, Box<dyn Error>> {
    let mark = &view.scene.2[index];
    if !view
        .scorches
        .placed_at(mark.position, mark.radius, mark.kind)?
    {
        return Ok(false);
    }
    let game = &view.battle.simulation;
    if !matches!(
        game.visibility_cell(0, [mark.position[0], mark.position[1]]),
        generals_sim::skirmish::visibility::Status::Clear
    ) {
        return Err("ordinary defeated observer did not reveal original static scorch".into());
    }
    // Source terrain clips the atlas to a cell-aligned rectangle. Include the
    // boundary cell around the authored radius in this uncovered-view check.
    let extent = mark.radius + 10.0;
    let mut low = Vec2::splat(f32::INFINITY);
    let mut high = Vec2::splat(f32::NEG_INFINITY);
    for dx in [-extent, extent] {
        for dy in [-extent, extent] {
            let [x, y] = [mark.position[0] + dx, mark.position[1] + dy];
            let world = Vec3::new(x, game.ground_height([x, y]), -y) * 0.1;
            let Ok(pixel) = view.camera.0.world_to_viewport(view.camera.1, world) else {
                return Ok(false);
            };
            if !pixel.is_finite() || !viewport.contains(pixel) {
                return Ok(false);
            }
            low = low.min(pixel);
            high = high.max(pixel);
        }
    }
    Ok((high - low).length_squared() > 1.0)
}

fn visible_parts(
    children: &Children,
    view: &View,
    viewport: Rect,
    sample: &mut Sample,
) -> Result<bool, Box<dyn Error>> {
    let mut found = false;
    for child in children {
        let Ok((mesh, transform, inherited, visible, handle)) = view.parts.get(*child) else {
            continue;
        };
        let material = view
            .materials
            .get(&handle.0)
            .ok_or("original world material is missing")?;
        if material.parameters.opacity <= 0.0 {
            continue;
        }
        if !inherited.get() || !visible.get() {
            continue;
        }
        let mesh = view
            .meshes
            .get(&mesh.0)
            .ok_or("original world mesh is missing")?;
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return Err("original world mesh has no source vertices".into());
        };
        if vertices.len() < 3 {
            continue;
        }
        let mut low = Vec2::splat(f32::INFINITY);
        let mut high = Vec2::splat(f32::NEG_INFINITY);
        for vertex in vertices {
            let world = transform.transform_point(Vec3::from_array(*vertex));
            let Ok(pixel) = view.camera.0.world_to_viewport(view.camera.1, world) else {
                return Ok(false);
            };
            low = low.min(pixel);
            high = high.max(pixel);
        }
        if !viewport.contains(low) || !viewport.contains(high) {
            return Ok(false);
        }
        found |= world_bounds_visible(viewport, low, high);
        if material.detail_texture.is_some() && material.mapper.is_some() {
            sample.detail.push((
                handle.0.id(),
                material
                    .parameters
                    .detail_uv_transform
                    .to_array()
                    .map(f32::to_bits),
            ));
        }
    }
    Ok(found)
}

fn world_bounds_visible(viewport: Rect, low: Vec2, high: Vec2) -> bool {
    viewport.contains(low) && viewport.contains(high) && (high - low).length_squared() > 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[test]
    fn small_world_crate_geometry_must_be_visible_but_need_not_fill_aircraft_bounds() {
        let viewport = Rect::from_corners(Vec2::ZERO, Vec2::new(800.0, 480.0));
        let low = Vec2::new(390.0, 230.0);
        let high = low + Vec2::new(8.0, 6.0);
        assert!(world_bounds_visible(viewport, low, high));
        assert!(!world_bounds_visible(
            viewport,
            low,
            Vec2::new(801.0, 236.0)
        ));
        assert!(!world_bounds_visible(viewport, low, low));
    }

    #[derive(Resource)]
    struct Frames {
        current: u64,
        before_fixed: u64,
    }

    #[test]
    fn accepted_second_sample_pauses_when_fixed_update_crosses_the_deadline() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                10,
            )))
            .insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(10)))
            .insert_resource(Frames {
                current: 29,
                before_fixed: 29,
            })
            .insert_resource(Check {
                mode: Mode::Float,
                groups: vec![
                    super::super::Group {
                        targets: vec![Target::Actor(0)],
                        image: "p04-boat-after.png",
                    },
                    super::super::Group {
                        targets: vec![Target::Actor(1)],
                        image: "p04-xp-1.png",
                    },
                ],
                group: 0,
                phase: Phase::Second,
                focus: [0.0; 3],
                frame: 0,
                sample: Some(Sample {
                    poses: vec![[0; 16]],
                    detail: Vec::new(),
                }),
                fountain: None,
                started: None,
                local_defeat_seen: true,
            });
        crate::playtest_view::register_capture(&mut app, false, "unused.png".into());
        app.add_systems(PreUpdate, |mut frames: ResMut<Frames>| {
            frames.before_fixed = frames.current;
        })
        .add_systems(FixedUpdate, |mut frames: ResMut<Frames>| {
            frames.current += 1;
        })
        .add_systems(
            PostUpdate,
            |mut check: ResMut<Check>,
             mut capture: ResMut<Capture>,
             mut time: ResMut<Time<Virtual>>,
             frames: Res<Frames>| {
                if matches!(check.phase, Phase::Second) && frames.current >= 30 {
                    record_sample(
                        &mut check,
                        &mut capture,
                        &mut time,
                        frames.current,
                        Sample {
                            poses: vec![[1; 16]],
                            detail: Vec::new(),
                        },
                    )
                    .unwrap();
                }
            },
        );
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Frames>().before_fixed, 29);
        assert_eq!(app.world().resource::<Frames>().current, 30);
        assert!(app.world().resource::<Time<Virtual>>().is_paused());
        assert!(matches!(app.world().resource::<Check>().phase, Phase::Next));
        app.update();
        assert_eq!(app.world().resource::<Frames>().current, 30);
    }
}

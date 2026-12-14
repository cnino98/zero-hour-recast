//! Drawable initialization, frame animation and world-object pose systems.
use super::{
    AnimatedPart, Animations, BTreeMap, BTreeSet, Clip, Clock, Draw, DrawPose, Frame, Geometry,
    Match, MeshPose, Model, ModelFlags, Player, Players, SOURCE_TO_RENDER, State, UnitVisual,
    WorldPlayer, clock, draw_visibility, lod, model_render, playback, police,
};
use bevy::prelude::*;

type AnimatedVisual = (
    Entity,
    &'static UnitVisual,
    &'static mut Players,
    Option<&'static Children>,
    Option<&'static mut crate::world::light_environment::DrawPose>,
    &'static mut Transform,
);

pub(super) type AnimatedMesh = (
    &'static AnimatedPart,
    &'static Mesh3d,
    &'static ChildOf,
    &'static mut Visibility,
    &'static mut Transform,
    Option<&'static mut crate::render::sorted_view::submission::ModelSubmission>,
    Option<&'static mut crate::world::light_environment::Bounds>,
    Option<&'static mut model_render::RigidMesh>,
);

fn update_truck_chassis(
    animations: &mut Animations,
    players: &mut Players,
    battle: &Match,
    id: usize,
    clock: &Clock,
    transform: &mut Transform,
    pose: Option<&mut DrawPose>,
) {
    let game = &battle.simulation;
    let unit = &game.entities[id];
    if unit.disabled_held() {
        return;
    }
    let Some(motion) = game.wheel_draw_motion(id) else {
        return;
    };
    let draw_type = players.draw_type(unit.type_index);
    let Some((module, rules)) =
        animations.draws[draw_type]
            .iter()
            .enumerate()
            .find_map(|(module, draw)| {
                (!players.0[module].omitted()).then_some(())?;
                draw.truck_wheels.as_ref().map(|rules| (module, rules))
            })
    else {
        return;
    };
    let suspension = animations.draws[unit.type_index]
        .iter()
        .find_map(|draw| draw.truck_wheels.as_ref())
        .expect("original truck suspension");
    let wheels = &mut players.0[module].truck_wheels;
    if clock.frame_milliseconds() != 0 && !battle.paused {
        wheels.update_chassis(rules, suspension, &motion, clock, &mut animations.random);
    }
    if let Some(pose) = pose {
        wheels.apply_chassis(clock.logic_frame_phase(), transform, pose);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct AnimationResources<'w> {
    animations: ResMut<'w, Animations>,
    clock: Res<'w, Clock>,
    geometry: Res<'w, Geometry>,
    detail: Option<Res<'w, crate::settings::graphics_settings::GameLod>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    timings: Option<Res<'w, crate::render::render_performance::Timings>>,
}

type DrawCamera = (&'static Transform, &'static Projection, &'static Camera);
type DrawCameraFilter = (
    With<crate::playtest_view::WorldCamera>,
    Without<AnimatedPart>,
    Without<UnitVisual>,
);

#[derive(bevy::ecs::system::SystemParam)]
pub struct DrawableResources<'w, 's> {
    particles: Option<ResMut<'w, crate::effects::particles::Particles>>,
    terrain: Option<Res<'w, crate::world::terrain::Terrain>>,
    visibility: Option<Res<'w, draw_visibility::DrawVisibility>>,
    camera: Query<'w, 's, DrawCamera, DrawCameraFilter>,
}

/// Native draw-module construction installs its empty-condition model before
/// `GameClient` asks for any player's first fog snapshot.
pub fn initialize(
    mut commands: Commands,
    battle: Res<Match>,
    mut animations: ResMut<Animations>,
    geometry: (
        Res<Geometry>,
        Option<Res<crate::settings::graphics_settings::GameLod>>,
    ),
    mut meshes: ResMut<Assets<Mesh>>,
    mut visuals: Query<AnimatedVisual, Without<AnimatedPart>>,
    parts: Query<&AnimatedPart>,
) {
    let battle = battle.into_inner();
    let (geometry, detail) = geometry;
    let geometry = geometry.into_inner();
    if !battle.started {
        return;
    }
    let animations = animations.as_mut();
    animations.lod = lod::Profile::from_detail(detail.as_deref());
    animations.reset_random(battle.generation);
    let mut order: Vec<_> = visuals
        .iter()
        .filter(|(_, visual, players, _, _, _)| {
            visual.generation == battle.generation
                && (players.0.is_empty()
                    || players.0.iter().any(|player| player.state == usize::MAX))
        })
        .map(|(entity, visual, _, _, _, _)| {
            (
                battle.simulation.entities[visual.index].drawable_birth(),
                entity,
            )
        })
        .collect();
    // Constructors run in creation order, independently of the later prepended
    // drawable update list. Each viewer shares this one client RNG stream.
    order.sort_unstable_by_key(|&(birth, _)| birth);
    for (_, entity) in order {
        let (_, visual, mut players, children, _, _) =
            visuals.get_mut(entity).expect("new drawable");
        let game = &battle.simulation;
        let actor = &game.entities[visual.index];
        let draw_type = animations.bind_unit_draws(
            &mut commands,
            children,
            &parts,
            &mut players,
            actor,
            game.tick,
        );
        let (owner, color) = draw_owner(battle, visual.index, geometry);
        for (module, player) in players.0.iter_mut().enumerate() {
            if player.state != usize::MAX {
                continue;
            }
            let draw = &animations.draws[draw_type][module];
            let initial = draw.select(&BTreeSet::new());
            playback::select(
                player,
                draw,
                &animations.clips,
                initial,
                &mut animations.random,
            );
            if draw.police {
                player.police_frame = Some(animations.random.real(0.0, 10.0));
            }
            let state = &animations.draws[draw_type][module].states[player.state];
            let model = state.render_model;
            player.model = model;
            player.owner = Some(owner);
            if let Some(model) = model {
                let pose = animations.pose(player, actor, module, game.tick, None);
                let frame = animations.draw_frame(player, game, visual.index, module, pose);
                geometry.spawn_module_parts(
                    &mut commands,
                    entity,
                    (module, model),
                    color,
                    &mut meshes,
                    &frame,
                );
            }
        }
    }
}

pub fn update(
    mut commands: Commands,
    battle: Res<Match>,
    mut resources: AnimationResources,
    mut visuals: Query<AnimatedVisual, Without<AnimatedPart>>,
    draw_parts: Query<&AnimatedPart>,
    mut parts: Query<AnimatedMesh>,
    mut draw: DrawableResources,
) {
    let timings = resources.timings.take();
    let _span = timings.as_deref().map(|timings| timings.span("animation"));
    let battle = battle.into_inner();
    if !battle.started {
        return;
    }
    resources.animations.lod = lod::Profile::from_detail(resources.detail.as_deref());
    let mut poses = BTreeMap::new();
    let mut posed_parts = Vec::new();
    let mut frame = begin_draw_frame(
        &mut resources,
        battle,
        draw.particles.as_deref_mut(),
        draw.visibility.as_deref(),
        &draw.camera,
        draw.terrain.as_deref(),
    );
    for (id, entity) in draw_order(battle, &visuals, frame.as_ref()) {
        let Some(entity) = entity else {
            if let (Some(frame), Some(particles)) = (&frame, draw.particles.as_deref_mut()) {
                frame.fire(particles, &mut resources.animations, id);
            }
            continue;
        };
        let (entity, visual, mut players, children, mut draw_pose, mut transform) =
            visuals.get_mut(entity).expect("ordered drawable");
        let unit = &battle.simulation.entities[visual.index];
        if !crate::playtest_view::drawable_present(&battle.simulation, visual.index) {
            continue;
        }
        let can_draw = tracked_building_visible(battle, id)
            || (!draw_visibility::hidden(draw.visibility.as_deref(), battle, id)
                && frame.as_ref().is_none_or(|frame| frame.in_view(id)));
        let draw_type = resources.animations.bind_unit_draws(
            &mut commands,
            children,
            &draw_parts,
            &mut players,
            unit,
            battle.simulation.tick,
        );
        if can_draw {
            update_truck_chassis(
                &mut resources.animations,
                &mut players,
                battle,
                id,
                &resources.clock,
                &mut transform,
                draw_pose.as_deref_mut(),
            );
        }
        let mut target = ModuleTarget::new(
            (entity, id, draw_type),
            battle,
            &resources.geometry,
            resources.animations.damage_thresholds,
            children,
        );
        let mut root_has_pose = false;
        for module in 0..players.0.len() {
            if players.0[module].omitted() {
                continue;
            }
            if can_draw {
                target.module = module;
                if let Some((model, frame)) = animate_visible_module(
                    &mut commands,
                    battle,
                    &mut resources,
                    &draw_parts,
                    &mut players.0[module],
                    &target,
                    draw.particles.as_deref_mut(),
                ) {
                    poses.insert((entity, module, model), frame);
                    root_has_pose = true;
                }
            }
            if let (Some(frame), Some(particles)) = (&mut frame, draw.particles.as_deref_mut()) {
                let module_draw = crate::effects::particles::ModuleDraw {
                    key: (id, module),
                    players: &players,
                    pose: draw_pose.as_deref(),
                };
                frame.module(particles, &mut resources.animations, &module_draw);
            }
        }
        if root_has_pose {
            posed_parts.extend(children.into_iter().flatten().copied());
        }
        if let (Some(frame), Some(particles)) = (&frame, draw.particles.as_deref_mut()) {
            frame.fire(particles, &mut resources.animations, id);
        }
    }
    if let (Some(frame), Some(particles)) = (frame, draw.particles.as_deref_mut()) {
        frame.finish(particles);
    }
    apply_poses(&mut resources.meshes, &mut parts, &poses, &posed_parts);
}

struct ModuleTarget<'a> {
    entity: Entity,
    id: usize,
    module: usize,
    draw_type: usize,
    owner: usize,
    color: Option<usize>,
    flags: ModelFlags,
    children: Option<&'a Children>,
}

impl<'a> ModuleTarget<'a> {
    fn new(
        (entity, id, draw_type): (Entity, usize, usize),
        battle: &Match,
        geometry: &Geometry,
        damage_thresholds: [f32; 2],
        children: Option<&'a Children>,
    ) -> Self {
        let (owner, color) = draw_owner(battle, id, geometry);
        Self {
            entity,
            id,
            draw_type,
            module: 0,
            owner,
            color,
            children,
            flags: object_conditions(battle, &battle.simulation.entities[id], damage_thresholds),
        }
    }
}

fn animate_visible_module(
    commands: &mut Commands,
    battle: &Match,
    resources: &mut AnimationResources,
    parts: &Query<&AnimatedPart>,
    player: &mut Player,
    target: &ModuleTarget<'_>,
    particles: Option<&mut crate::effects::particles::Particles>,
) -> Option<(usize, Frame)> {
    advance_police(
        &mut resources.animations,
        player,
        battle,
        (target.id, target.module, target.draw_type),
        resources.clock.logic_step(),
        particles,
    );
    let frame = resources.animations.animate_module(
        player,
        battle,
        (target.id, target.module),
        target.owner,
        &target.flags,
        &resources.clock.time(battle.simulation.tick),
    );
    let state = &resources.animations.draws[target.draw_type][target.module].states[player.state];
    if replace_draw_model(
        player,
        (target.module, state),
        target.owner,
        commands,
        target.children,
        parts,
    ) {
        if let Some(model) = state.render_model {
            resources.geometry.spawn_module_parts(
                commands,
                target.entity,
                (target.module, model),
                target.color,
                &mut resources.meshes,
                &frame,
            );
        }
        // Deferred old children keep their old model key, so they cannot
        // receive another draw module's new pose in this frame.
        None
    } else {
        state.render_model.map(|model| (model, frame))
    }
}

fn advance_police(
    animations: &mut Animations,
    player: &mut Player,
    battle: &Match,
    (id, module, draw_type): (usize, usize, usize),
    step: f32,
    particles: Option<&mut crate::effects::particles::Particles>,
) {
    let color = police::advance(
        player,
        &animations.draws[draw_type][module],
        &animations.clips,
        step,
    );
    if let (Some(color), Some(particles)) = (color, particles) {
        police::update_light(
            &mut animations.police_lights,
            battle,
            id,
            module,
            color,
            particles,
        );
    }
}

fn draw_owner(battle: &Match, id: usize, geometry: &Geometry) -> (usize, Option<usize>) {
    let owner = battle
        .simulation
        .apparent_disguise_owner(id, battle.viewed_player());
    (owner, geometry.player_color(&battle.simulation, owner))
}

fn tracked_building_visible(battle: &Match, id: usize) -> bool {
    let game = &battle.simulation;
    game.player_observer_enabled()
        && game.catalog[game.entities[id].type_index].sight.immobile
        && (0..game.slots.len()).any(|owner| {
            matches!(
                game.visibility_status(owner, id),
                generals_sim::skirmish::visibility::Status::Clear
                    | generals_sim::skirmish::visibility::Status::Partial
            )
        })
}

pub(super) fn replace_draw_model(
    player: &mut Player,
    (module, state): (usize, &State),
    owner: usize,
    commands: &mut Commands,
    children: Option<&Children>,
    parts: &Query<&AnimatedPart>,
) -> bool {
    if player.model == state.render_model && player.owner == Some(owner) {
        return false;
    }
    if let Some(model) = player.model {
        despawn_draw_parts(commands, children, parts, Some((module, model)));
    }
    player.model = state.render_model;
    player.owner = Some(owner);
    true
}

fn begin_draw_frame<'a>(
    resources: &mut AnimationResources,
    battle: &'a Match,
    particles: Option<&mut crate::effects::particles::Particles>,
    visibility: Option<&'a draw_visibility::DrawVisibility>,
    camera: &Query<DrawCamera, DrawCameraFilter>,
    terrain: Option<&crate::world::terrain::Terrain>,
) -> Option<crate::effects::particles::DrawFrame<'a>> {
    // SkirmishGameOptionsMenu::startGame and QuitMenu restart reseed both
    // logic and client streams through InitRandom(the selected game seed).
    resources.animations.reset_random(battle.generation);
    let particles = particles?;
    police::retire_lights(&mut resources.animations.police_lights, battle, particles);
    let committed = !battle.paused && resources.clock.frame_milliseconds() != 0;
    let (transform, projection, camera) = camera.single().ok()?;
    let region = crate::effects::particles::drawable_region(
        transform,
        projection,
        camera,
        terrain?.draw_region(),
    );
    Some(crate::effects::particles::DrawFrame::new(
        particles, battle, visibility, region, committed,
    ))
}

fn draw_order(
    battle: &Match,
    visuals: &Query<AnimatedVisual, Without<AnimatedPart>>,
    frame: Option<&crate::effects::particles::DrawFrame<'_>>,
) -> Vec<(usize, Option<Entity>)> {
    let mut objects: BTreeMap<_, _> = visuals
        .iter()
        .filter(|(_, visual, _, _, _, _)| visual.generation == battle.generation)
        .map(|(entity, visual, _, _, _, _)| (visual.index, Some(entity)))
        .collect();
    if let Some(frame) = frame {
        for id in frame.extra_objects() {
            objects.entry(id).or_insert(None);
        }
    }
    let mut order: Vec<_> = objects.into_iter().collect();
    order.sort_unstable_by_key(|&(id, _)| {
        std::cmp::Reverse(battle.simulation.entities[id].drawable_birth())
    });
    order
}

fn despawn_draw_parts(
    commands: &mut Commands,
    children: Option<&Children>,
    parts: &Query<&AnimatedPart>,
    target: Option<(usize, usize)>,
) {
    for &child in children.into_iter().flatten() {
        if parts
            .get(child)
            .is_ok_and(|part| target.is_none_or(|target| (part.module, part.model) == target))
        {
            commands.entity(child).despawn();
        }
    }
}

impl Animations {
    pub(super) fn animate_module(
        &mut self,
        player: &mut Player,
        battle: &Match,
        key: (usize, usize),
        draw_owner: usize,
        flags: &ModelFlags,
        time: &clock::FrameTime,
    ) -> Frame {
        if player.owner != Some(draw_owner) {
            player.sampled = None;
        }
        let (id, module) = key;
        let unit = &battle.simulation.entities[id];
        self.advance(player, unit, module, flags, time, battle.paused);
        let barrel = battle
            .simulation
            .presentation
            .shots
            .iter()
            .find(|shot| shot.source == id)
            .map(|shot| (shot.weapon_slot, shot.barrel));
        let pose = self.pose(player, unit, module, battle.simulation.tick, barrel);
        self.draw_frame(player, &battle.simulation, id, module, pose)
    }

    fn bind_unit_draws(
        &self,
        commands: &mut Commands,
        children: Option<&Children>,
        parts: &Query<&AnimatedPart>,
        players: &mut Players,
        unit: &generals_sim::skirmish::Entity,
        tick: u64,
    ) -> usize {
        let appearance = unit.disguised_appearance();
        let draw_type = appearance.map_or(unit.type_index, |appearance| appearance.type_index);
        let disguise = appearance.map(|_| (draw_type, unit.disguise_drawable_revision()));
        if players
            .0
            .first()
            .is_some_and(|player| player.drawn_disguise != disguise)
        {
            despawn_draw_parts(commands, children, parts, None);
            players.0.clear();
        }
        if players.0.is_empty() {
            players.0 = (0..self.draws[draw_type].len())
                .map(|module| {
                    let mut player =
                        self.lod
                            .construct(&self.draws[draw_type][module], unit.position, tick);
                    player.drawn_disguise = disguise;
                    player
                })
                .collect();
        }
        draw_type
    }
}

pub(super) fn object_conditions(
    battle: &Match,
    unit: &generals_sim::skirmish::Entity,
    thresholds: [f32; 2],
) -> ModelFlags {
    let mut flags = battle.simulation.model_flag_mask(unit, thresholds);
    if unit.disguised_appearance().is_some() {
        flags.insert("DISGUISED");
    }
    flags
}

pub(super) fn construction_height(
    state: &State,
    unit: &generals_sim::skirmish::UnitType,
    progress: f32,
) -> f32 {
    if state
        .flags
        .contains("ADJUST_HEIGHT_BY_CONSTRUCTION_PERCENT")
    {
        let height = unit.geometry_bounds.max_height;
        let constructed = height * progress;
        -height + constructed
    } else {
        0.0
    }
}

pub(super) fn apply_poses(
    meshes: &mut Assets<Mesh>,
    parts: &mut Query<AnimatedMesh>,
    poses: &BTreeMap<(Entity, usize, usize), Frame>,
    posed_parts: &[Entity],
) {
    // Drawable children retain authored part order. Other actors and map props
    // cannot consume these root/model poses and need no mesh-query scan.
    for &entity in posed_parts {
        let Ok((part, mesh, parent, mut visibility, mut transform, submission, bounds, rigid)) =
            parts.get_mut(entity)
        else {
            continue;
        };
        let Some(frame) = poses.get(&(parent.parent(), part.module, part.model)) else {
            continue;
        };
        let view_height = frame.height_offset * SOURCE_TO_RENDER;
        if transform.translation.y.to_bits() != view_height.to_bits() {
            transform.translation.y = view_height;
        }
        if let Some(mut bounds) = bounds {
            bounds.native_height = frame.height_offset;
        }
        let Some(pose) = &frame.meshes else {
            continue;
        };
        if let Some(mut submission) = submission
            && let Some(mesh_pose) = pose.get(part.binding.mesh)
        {
            let bound =
                crate::render::sorted_view::submission::bound_transform(mesh_pose.bound_transform);
            if submission.bound_transform.to_cols_array().map(f32::to_bits)
                != bound.to_cols_array().map(f32::to_bits)
            {
                submission.bound_transform = bound;
            }
        }
        if let Some(matrix) = pose
            .get(part.binding.mesh)
            .and_then(|pose| pose.rigid_transform)
        {
            let Some(mut rigid) = rigid else {
                error!("Original rigid animation lacks shared local geometry");
                continue;
            };
            let current =
                model_render::RigidMesh::new(matrix, pose[part.binding.mesh].model_offset);
            if rigid.local != current.local {
                rigid.local = current.local;
            }
            if rigid.model_offset != current.model_offset {
                rigid.model_offset = current.model_offset;
            }
            visibility.set_if_neq(if pose[part.binding.mesh].visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            continue;
        }
        let Some(current) = meshes.get(&mesh.0) else {
            continue;
        };
        let result =
            model_render::deformation_matches(current, &part.binding, pose).and_then(|unchanged| {
                // MeshClass::Render rejects hidden subobjects before skin upload.
                // Keep sampling the original pose, but leave its last uploaded
                // vertices until a visible pose compares against this Mesh.
                // Validation above still reports malformed hidden bindings.
                if unchanged || !pose[part.binding.mesh].visible {
                    Ok(pose[part.binding.mesh].visible)
                } else {
                    let mut mesh = meshes.get_mut(&mesh.0).expect("existing animated mesh");
                    model_render::deform(&mut mesh, &part.binding, pose)
                }
            });
        match result {
            Ok(visible) => {
                visibility.set_if_neq(if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            Err(error) => error!("Original animated mesh: {error}"),
        }
    }
}

type WorldVisual = (
    Entity,
    &'static mut WorldPlayer,
    Option<&'static Children>,
    &'static mut Visibility,
);

pub fn initialize_world(
    commands: Commands,
    battle: Res<Match>,
    resources: AnimationResources,
    visuals: Query<WorldVisual, Without<AnimatedPart>>,
    parts: Query<AnimatedMesh>,
) {
    update_world_players(commands, battle, resources, visuals, parts, true);
}

pub fn update_world(
    commands: Commands,
    battle: Res<Match>,
    resources: AnimationResources,
    visuals: Query<WorldVisual, Without<AnimatedPart>>,
    parts: Query<AnimatedMesh>,
) {
    update_world_players(commands, battle, resources, visuals, parts, false);
}

fn update_world_players(
    mut commands: Commands,
    battle: Res<Match>,
    resources: AnimationResources,
    mut visuals: Query<WorldVisual, Without<AnimatedPart>>,
    mut parts: Query<AnimatedMesh>,
    initializing: bool,
) {
    let AnimationResources {
        mut animations,
        clock,
        geometry,
        mut meshes,
        timings,
        detail,
    } = resources;
    let _span = timings
        .as_deref()
        .map(|timings| timings.span("world_animation"));
    let profile = lod::Profile::from_detail(detail.as_deref());
    let battle = battle.into_inner();
    let geometry = geometry.into_inner();
    if !battle.started {
        return;
    }
    let Animations {
        world_draws,
        clips,
        models,
        rigid_meshes,
        random,
        ..
    } = &mut *animations;
    let mut poses = BTreeMap::new();
    let mut posed_parts = Vec::new();
    for (entity, mut visual, children, mut visibility) in &mut visuals {
        let draw = &world_draws[&visual.original_model];
        if profile.bind_world(&mut visual, draw, battle.generation, battle.simulation.tick)
            && let Some(children) = children
        {
            for child in children {
                commands.entity(*child).despawn();
            }
        }
        if visual.player.omitted() {
            continue;
        }
        if initializing && visual.player.state != usize::MAX {
            continue;
        }
        let visible = visual.source.is_none_or(|index| {
            let supply = &battle.simulation.supplies[index];
            battle.simulation.entities[supply.object].exists()
        });
        if visual.source.is_some() {
            visibility.set_if_neq(if visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        // W3DGhostObject owns noncatalog root visibility. Its frozen clone
        // remains visible while this original drawable is obscured.
        if *visibility == Visibility::Hidden && visual.player.state != usize::MAX {
            continue;
        }
        if !battle.paused || visual.player.state == usize::MAX {
            playback::select(&mut visual.player, draw, clips, 0, random);
        }
        let state = &draw.states[visual.player.state];
        if initializing || battle.paused {
            visual.player.last_sync_ms = clock.time(battle.simulation.tick).milliseconds;
        } else {
            playback::update(
                &mut visual.player,
                draw,
                clips,
                [0.0; 2],
                &clock.time(battle.simulation.tick),
            );
        }
        let pose = world_pose(&mut visual.player, draw, models, clips, rigid_meshes);
        let frame = Frame {
            supply: None,
            meshes: pose,
            height_offset: 0.0,
        };
        if visual.player.model != state.model {
            if let Some(children) = children {
                for child in children {
                    commands.entity(*child).despawn();
                }
            }
            visual.player.model = state.model;
            if let Some(model) = state.model {
                geometry.spawn_unit_parts(&mut commands, entity, model, None, &mut meshes, &frame);
            }
        } else if let Some(model) = state.model {
            poses.insert((entity, 0, model), frame);
            posed_parts.extend(children.into_iter().flatten().copied());
        }
    }
    apply_poses(&mut meshes, &mut parts, &poses, &posed_parts);
}

pub(super) fn world_pose(
    player: &mut Player,
    draw: &Draw,
    models: &[Model],
    clips: &BTreeMap<String, Clip>,
    rigid_meshes: &[Vec<bool>],
) -> Option<Vec<MeshPose>> {
    let state = &draw.states[player.state];
    let sample = player.sample(state, [0.0; 4]);
    if player.sampled == Some(sample) && player.model == state.model {
        return None;
    }
    let model = state.model?;
    let clip = player
        .animation(draw)
        .and_then(|(_, motion)| clips.get(&motion.name));
    match models[model].controlled_render_pose_and_bones(
        clip,
        player.frame,
        &[],
        &rigid_meshes[model],
    ) {
        Ok((pose, _)) => {
            player.sampled = Some(sample);
            Some(pose)
        }
        Err(error) => {
            error!("Original world animation: {error}");
            None
        }
    }
}

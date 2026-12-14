//! Executable-bound presentation continuation. Native `W3DModelDraw::xfer` stores
//! recoil, hide/show overrides and ordinary animation progress; this port format
//! also retains transition clocks so replay checkpoints resume the same draw.
use super::{Animations, Clock, Player, Players, WorldPlayer, playback::Random};
use crate::{
    persistence::{decode_value, encode_value},
    playtest::Match,
    playtest_view::{self, UnitVisual, WorldPlacement, ghosts::saved as ghosts},
};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use serde::Deserialize;
use std::collections::BTreeSet;

const VERSION: u8 = 2;

#[derive(Deserialize)]
struct Saved {
    version: u8,
    random: Random,
    clock: Clock,
    actors: Vec<(usize, Vec<Player>)>,
    world: Vec<(usize, usize, Option<usize>, Player)>,
    thrust: Vec<(u64, super::thrust::State)>,
    ghosts: ghosts::Saved,
    physical: crate::effects::physical_debris::saved::Saved,
    visibility: Option<super::draw_visibility::DrawVisibility>,
}

fn decode(bytes: &[u8]) -> Result<(Saved, Option<crate::world::sway::saved::Saved>), String> {
    match bytes.first().copied() {
        Some(1) => decode_value(bytes).map(|saved| (saved, None)),
        Some(VERSION) => decode_value::<(Saved, crate::world::sway::saved::Saved)>(bytes)
            .map(|(saved, sway)| (saved, Some(sway))),
        _ => Err("Invalid saved draw version".into()),
    }
}

pub fn capture(world: &mut World) -> Result<Vec<u8>, String> {
    let ghosts = ghosts::capture(world)?;
    let physical = crate::effects::physical_debris::saved::capture(world)?;
    let mut projectiles = world.query::<(
        &crate::effects::projectile_render::ProjectileVisual,
        &super::thrust::State,
    )>();
    let mut actors = world.query::<(&UnitVisual, &Players)>();
    let mut neutrals = world.query::<(&WorldPlacement, &WorldPlayer)>();
    let battle = world.resource::<Match>();
    let actors: Vec<_> = actors
        .iter(world)
        .filter(|(visual, _)| visual.generation == battle.generation)
        .map(|(visual, players)| (visual.index, &players.0))
        .collect();
    let neutrals: Vec<_> = neutrals
        .iter(world)
        .map(|(native, player)| {
            (
                native.0,
                player.original_model,
                player.source,
                &player.player,
            )
        })
        .collect();
    let thrust: Vec<_> = projectiles
        .iter(world)
        .filter(|(visual, _)| visual.generation == battle.generation)
        .map(|(visual, state)| (visual.id, state))
        .collect();
    let animations = world.resource::<Animations>();
    encode_value(&(
        VERSION,
        &animations.random,
        world.resource::<Clock>(),
        actors,
        neutrals,
        thrust,
        ghosts,
        physical,
        world
            .get_resource::<super::draw_visibility::DrawVisibility>()
            .filter(|cache| cache.current(battle)),
        crate::world::sway::saved::capture(world),
    ))
}

pub fn validate(bytes: &[u8], world: &World) -> Result<(), String> {
    let (saved, sway) = decode(bytes)?;
    let animations = world.resource::<Animations>();
    let game = &world.resource::<Match>().simulation;
    if !(1..=VERSION).contains(&saved.version) || !saved.clock.valid_saved() {
        return Err("Invalid saved draw clock/version".into());
    }
    let mut ids = BTreeSet::new();
    for (id, players) in &saved.actors {
        let actor = game
            .entities
            .get(*id)
            .ok_or("Saved drawable object is missing")?;
        if !ids.insert(*id) {
            return Err("Duplicate saved drawable".into());
        }
        for (module, player) in players.iter().enumerate() {
            let draw = animations
                .draws
                .get(player.draw_type(actor.type_index))
                .and_then(|draws| draws.get(module))
                .ok_or("Saved draw module is missing")?;
            validate_player(player, draw, animations, game.players.len())?;
        }
    }
    ids.clear();
    for (index, model, source, player) in &saved.world {
        if *index
            >= world
                .resource::<crate::playtest_view::WorldObjects>()
                .0
                .len()
            || !ids.insert(*index)
            || source.is_some_and(|source| source >= game.supplies.len())
        {
            return Err("Invalid saved neutral drawable".into());
        }
        let draw = animations
            .world_draws
            .get(model)
            .ok_or("Saved neutral draw module is missing")?;
        validate_player(player, draw, animations, game.players.len())?;
    }
    let mut projectiles = BTreeSet::new();
    for (id, state) in &saved.thrust {
        if !state.valid_saved()
            || !projectiles.insert(*id)
            || !game
                .projectiles
                .iter()
                .any(|projectile| projectile.id == *id)
        {
            return Err("Invalid saved projectile draw phase".into());
        }
    }
    crate::effects::physical_debris::saved::validate(&saved.physical, world)?;
    if let Some(visibility) = &saved.visibility {
        visibility.validate_saved(game)?;
    }
    if let Some(sway) = &sway {
        crate::world::sway::saved::validate(sway, world)?;
    }
    ghosts::validate(&saved.ghosts, world)
}

fn validate_player(
    player: &Player,
    draw: &super::Draw,
    animations: &Animations,
    owners: usize,
) -> Result<(), String> {
    if ![player.frame, player.direction, player.speed]
        .iter()
        .all(|value| value.is_finite())
        || !player.position.iter().all(|value| value.is_finite())
        || player
            .model
            .is_some_and(|model| model >= animations.models.len())
        || player
            .pending
            .is_some_and(|state| state >= draw.states.len())
        || player.owner.is_some_and(|owner| owner >= owners)
    {
        return Err("Invalid saved animation player".into());
    }
    if !player.truck_wheels.valid_saved()
        || !player.treads.valid_saved(&animations.models)
        || player.police_frame.is_some_and(|frame| !frame.is_finite())
        || player
            .pending_duration
            .is_some_and(|duration| !duration.is_finite())
    {
        return Err("Invalid saved wheel, tread or animation clock".into());
    }
    if player.omitted() {
        let mut expected = Player::new(player.position, player.tick);
        expected.state = player.state;
        expected.drawn_disguise = player.drawn_disguise;
        return if draw.minimum_lod > 0 && encode_value(player)? == encode_value(&expected)? {
            Ok(())
        } else {
            Err("Invalid saved omitted draw module".into())
        };
    }
    let meshes = draw
        .states
        .get(player.state)
        .and_then(|state| state.model)
        .map_or(0, |model| animations.models[model].meshes.len());
    if !player.muzzle.valid_saved(meshes) {
        return Err("Invalid saved weapon recoil".into());
    }
    if player.state != usize::MAX {
        let state = draw
            .states
            .get(player.state)
            .ok_or("Saved animation condition is missing")?;
        if !state.motions.is_empty() && player.choice >= state.motions.len() {
            return Err("Saved animation choice is missing".into());
        }
    }
    if let Some((state, choice)) = player.retained_animation
        && draw
            .states
            .get(state)
            .and_then(|state| state.motions.get(choice))
            .is_none()
    {
        return Err("Saved retained animation is missing".into());
    }
    Ok(())
}

pub fn restore(bytes: &[u8], world: &mut World) -> Result<(), String> {
    validate(bytes, world)?;
    let (mut saved, sway) = decode(bytes)?;
    // setup_scene creates neutral roots; the regular unit renderer creates the
    // actor roots without evaluating animation or consuming the client stream.
    world
        .run_system_once(playtest_view::render)
        .map_err(|error| error.to_string())?;
    let generation = world.resource::<Match>().generation;
    saved.clock.rebind(generation);
    world.insert_resource(saved.clock);
    {
        let mut animations = world.resource_mut::<Animations>();
        animations.random = saved.random;
        animations.generation = Some(generation);
        animations.police_lights.clear();
    }
    let roots: std::collections::BTreeMap<_, _> = world
        .query::<(Entity, &UnitVisual)>()
        .iter(world)
        .map(|(entity, visual)| (visual.index, entity))
        .collect();
    for (id, mut players) in saved.actors {
        let Some(&root) = roots.get(&id) else {
            if playtest_view::drawable_present(&world.resource::<Match>().simulation, id) {
                return Err("Live saved actor has no restored drawable".into());
            }
            continue;
        };
        for (module, player) in players.iter_mut().enumerate() {
            player.owner = None;
            if player.omitted() {
                retire_omitted_parts(world, root, Some(module));
            }
        }
        world.entity_mut(root).insert(Players(players));
    }
    let roots: std::collections::BTreeMap<_, _> = world
        .query::<(Entity, &WorldPlacement, &WorldPlayer)>()
        .iter(world)
        .map(|(entity, native, _)| (native.0, entity))
        .collect();
    for (index, original_model, source, mut player) in saved.world {
        let root = *roots
            .get(&index)
            .ok_or("Restored neutral drawable is missing")?;
        player.owner = None;
        player.model = None;
        if player.omitted() {
            retire_omitted_parts(world, root, None);
        }
        world.entity_mut(root).insert(WorldPlayer {
            original_model,
            source,
            player,
            generation: Some(generation),
        });
    }
    let visibility = saved.visibility.map_or_else(
        super::draw_visibility::DrawVisibility::new,
        |mut visibility| {
            visibility.rebind_saved(generation);
            visibility
        },
    );
    world.insert_resource(visibility);
    restore_thrust(saved.thrust, world)?;
    crate::effects::physical_debris::saved::restore(saved.physical, world)?;
    ghosts::restore(saved.ghosts, world)?;
    crate::world::sway::saved::restore(sway, world);
    Ok(())
}

fn retire_omitted_parts(world: &mut World, root: Entity, module: Option<usize>) {
    let children: Vec<_> = world
        .get::<Children>(root)
        .into_iter()
        .flatten()
        .copied()
        .filter(|child| {
            module.is_none_or(|module| {
                world
                    .get::<super::AnimatedPart>(*child)
                    .is_some_and(|part| part.module == module)
            })
        })
        .collect();
    for child in children {
        world.entity_mut(child).despawn();
    }
}

fn restore_thrust(
    saved: Vec<(u64, super::thrust::State)>,
    world: &mut World,
) -> Result<(), String> {
    world
        .run_system_once(crate::effects::projectile_render::update)
        .map_err(|error| error.to_string())?;
    let roots: std::collections::BTreeMap<_, _> = world
        .query::<(Entity, &crate::effects::projectile_render::ProjectileVisual)>()
        .iter(world)
        .map(|(entity, visual)| (visual.id, entity))
        .collect();
    for (id, state) in saved {
        // A projectile whose native render transform retired between the last
        // rendered frame and the save's logic boundary has no new drawable.
        if let Some(&entity) = roots.get(&id) {
            world.entity_mut(entity).insert(state);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_omitted_module_accepts_only_a_pristine_gated_slot() {
        use generals_assets::{content, virtual_assets::Asset};
        let source = content::scan(Asset {
            path: "draw.ini".into(), origin: "saved draw LOD".into(),
            bytes: b"Object Item\nDraw=W3DModelDraw Tag\nMinLODRequired=MEDIUM\nDefaultConditionState\nModel=None\nEnd\nEnd\nEnd\n".to_vec(),
        }).unwrap();
        let modules =
            crate::skirmish_data::blocks(&source.declarations[0].lines, 0, "Draw").unwrap();
        let mut draw = super::super::data::parse(modules[0]).unwrap();
        let animations = Animations::effect_fixture(0);
        for (state, valid) in [
            (0, true),
            (usize::MAX, true),
            (usize::MAX - 1, true),
            (usize::MAX - 2, false),
        ] {
            let mut player = Player::new([12.0, 34.0], 56);
            player.state = state;
            let bytes = encode_value(&player).unwrap();
            let mut restored: Player = decode_value(&bytes).unwrap();
            assert_eq!(encode_value(&restored).unwrap(), bytes);
            assert_eq!(
                validate_player(&restored, &draw, &animations, 1).is_ok(),
                valid
            );
            if restored.omitted() {
                restored.pending = Some(0);
                assert!(validate_player(&restored, &draw, &animations, 1).is_err());
                restored.pending = None;
                restored.frame = f32::NAN;
                assert!(validate_player(&restored, &draw, &animations, 1).is_err());
            }
        }
        let mut omitted = Player::new([0.0; 2], 0);
        omitted.state = usize::MAX - 1;
        draw.minimum_lod = 0;
        assert!(validate_player(&omitted, &draw, &animations, 1).is_err());
    }

    #[test]
    fn legacy_draw_payload_is_readable_but_incomplete_current_extensions_reject() {
        let empty = encode_value(&Vec::<u8>::new()).unwrap();
        let old = (
            1_u8,
            Random::new(17),
            Clock::new(),
            Vec::<(usize, Vec<Player>)>::new(),
            Vec::<(usize, usize, Option<usize>, Player)>::new(),
            Vec::<(u64, super::super::thrust::State)>::new(),
            decode_value::<ghosts::Saved>(&empty).unwrap(),
            decode_value::<crate::effects::physical_debris::saved::Saved>(&empty).unwrap(),
            None::<super::super::draw_visibility::DrawVisibility>,
        );
        let legacy = encode_value(&old).unwrap();
        assert!(decode(&legacy).unwrap().1.is_none());
        let mut current_prefix = legacy.clone();
        current_prefix[0] = VERSION;
        assert!(
            decode(&current_prefix).is_err(),
            "v2 absence must not fall back to v1"
        );
        let mut current = current_prefix;
        current.extend_from_slice(&empty);
        assert!(decode(&current).unwrap().1.is_some());
        current.pop();
        assert!(decode(&current).is_err());
        let mut extra = legacy;
        extra.push(0);
        assert!(
            decode(&extra).is_err(),
            "legacy trailing data remains malformed"
        );
    }

    #[test]
    fn checkpoint_retains_fractional_frame_pending_transition_and_next_client_random() {
        let mut player = Player::new([2.5, -7.0], 73);
        player.state = 2;
        player.pending = Some(4);
        player.frame = 13.625;
        player.direction = -1.0;
        player.speed = 0.875;
        player.last_sync_ms = 2417;
        player.retained_animation = Some((1, 2));
        player.duration = Some((71, 37, true));
        player.pending_duration = Some(19.5);
        player.manual_frame = Some((70, 6));
        player.police_frame = Some(11.25);
        player.sampled = Some((2, Some(0), (1, 2), 0, [0; 4]));
        let mut random = Random::new(813);
        for _ in 0..23 {
            random.real(-3.0, 4.0);
        }
        let bytes = encode_value(&(&player, &random)).unwrap();
        let (restored, mut resumed): (Player, Random) = decode_value(&bytes).unwrap();
        assert_eq!(restored.frame.to_bits(), 13.625_f32.to_bits());
        assert_eq!(restored.last_sync_ms, 2417);
        assert_eq!(restored.pending, Some(4));
        assert_eq!(restored.retained_animation, Some((1, 2)));
        assert_eq!(restored.duration, Some((71, 37, true)));
        assert!(restored.sampled.is_none());
        assert_eq!(
            encode_value(&restored).unwrap(),
            encode_value(&player).unwrap()
        );
        for _ in 0..32 {
            assert_eq!(
                random.real(-10.0, 20.0).to_bits(),
                resumed.real(-10.0, 20.0).to_bits()
            );
        }
    }
}

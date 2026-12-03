use super::*;
use crate::skirmish::{
    Faction, Kind,
    tests::{fixture_type, game},
};

fn rules(locomotive: bool) -> Rules {
    Rules {
        locomotive,
        path_prefix: "Railroad".into(),
        crash_template: String::new(),
        carriages: Vec::new(),
        boarding_speed: 1.0,
        kill_speed: 1.0,
        speed_max: 5.0,
        acceleration: 1.03,
        braking: 0.97,
        friction: 0.995,
        station_frames: 300,
        running_sound: "TrainRunningLoop".into(),
        clack_sound: "TrainClicketyClack".into(),
        whistle_sound: "TrainWhistle".into(),
        big_impact_sound: String::new(),
        small_impact_sound: String::new(),
        meaty_impact_sound: String::new(),
    }
}
fn waypoint(id: i32, name: &str, x: f32, links: &[i32]) -> AiWaypoint {
    AiWaypoint {
        id,
        name: name.into(),
        position: [x, 200.0],
        labels: Vec::new(),
        links: links.to_vec(),
        bidirectional: false,
    }
}
fn straight_track() -> Arc<Track> {
    Arc::new(
        track(
            &[
                waypoint(0, "start", 100.0, &[1]),
                waypoint(1, "middle", 1100.0, &[2]),
                waypoint(2, "middle2", 2100.0, &[3]),
                waypoint(3, "end", 3100.0, &[]),
            ],
            [100.0, 200.0, 0.0],
            |_| 0.0,
        )
        .unwrap(),
    )
}

#[test]
fn train_contacts_distinguish_active_ends_from_interior_and_inactive_cars() {
    use crate::skirmish::physical_ocl::{CollisionRules, LiveRules, MotionRules};

    for (loaded, flags, trailer, physics, killed) in [
        (true, 0, true, false, false), // Attached interior has no cached physics.
        (true, 0, false, false, true), // Actual caboose.
        (true, LEAD, true, false, true), // Stranded lead, even with a trailer.
        (false, LEAD, false, false, false),
        (true, WAITING | LEAD, false, false, false),
        (true, END | LEAD, false, false, false),
        (true, 0, true, true, false), // A real PhysicsBehavior retains generic crush.
    ] {
        let mut game = game();
        let mut engine_type = fixture_type(Faction::Civilian, Kind::Vehicle);
        engine_type.name = "TrainEngine".into();
        engine_type.railroad = Some(Arc::new(rules(true)));
        let engine_kind = game.catalog.len();
        game.catalog.push(engine_type);
        let mut car_type = fixture_type(Faction::Civilian, Kind::Vehicle);
        car_type.name = "TrainCoal".into();
        car_type.railroad = Some(Arc::new(rules(false)));
        car_type.live_physics = Some(LiveRules {
            truck_suspension: false,
            motion: MotionRules {
                center_of_mass_offset: 0.0,
                mass: 50.0,
                gravity: -0.1,
                stiffness: 0.5,
                forward_friction: 0.15,
                lateral_friction: 0.15,
                aerodynamic_friction: 0.0,
                angular_factor: 2.0,
                allow_bouncing: true,
            },
            resistance: 0.0,
            kill_when_resting: false,
            collision: CollisionRules {
                stiffness: 0.5,
                rubble_height: 5.0,
                allow_force: true,
                weapons: [None, None],
            },
            shock_rotation: [0.0; 3],
            min_fall_speed: 0.0,
            fall_damage_factor: 0.0,
        });
        crate::skirmish::tests::register_update(&mut car_type, "RailroadBehavior");
        if physics {
            crate::skirmish::tests::register_update(&mut car_type, "PhysicsBehavior");
        }
        let car_kind = game.catalog.len();
        game.catalog.push(car_type);
        let engine = game.spawn(engine_kind, game.neutral_owner(), [200.0, 200.0], true);
        let car = game.spawn(car_kind, game.neutral_owner(), [225.0, 200.0], true);
        let state = game.entities[engine].railroad.as_mut().unwrap();
        state.track = Some(straight_track());
        state.flags = LEAD;
        state.own.speed = 0.5; // Below kill speed: generic physics still takes crush damage.
        let state = game.entities[car].railroad.as_mut().unwrap();
        state.track = loaded.then(straight_track);
        state.flags = flags;
        state.trailer = trailer.then_some(usize::MAX); // Source tests the stored ID, not lookup.
        let health = game.entities[car].health;
        let position = game.object_position(car);
        assert_eq!(game.object_physics_mass(car).is_some(), physics);
        // An update temporarily owns the rail state; Object's cached interface
        // identity remains fixed while that state is outside the actor.
        let rail = game.entities[car].railroad.take();
        assert_eq!(game.object_physics_mass(car).is_some(), physics);
        game.entities[car].railroad = rail;
        game.railroad_collision(engine, car, [200.0, 200.0, 0.0]);
        assert_eq!(game.entities[car].is_effectively_dead(), killed);
        if !killed {
            assert!(game.entities[car].health > 0.0);
            if physics {
                assert!(game.entities[car].health < health);
            } else {
                assert_eq!(game.entities[car].health.to_bits(), health.to_bits());
                assert_eq!(
                    game.object_position(car).map(f32::to_bits),
                    position.map(f32::to_bits)
                );
            }
        }
    }
}

#[test]
fn native_first_link_uses_actual_waypoint_names_and_strict_interval_endpoints() {
    let waypoints = [
        waypoint(9, "Far", 1000.0, &[]),
        waypoint(1, "TrainTunnel", 100.0, &[2, 9]),
        waypoint(2, "TrainStation", 200.0, &[]),
    ];
    let track = track(&waypoints, [100.0, 200.0, 0.0], |_| 0.0).unwrap();
    assert_eq!(
        track
            .points
            .iter()
            .map(|point| point.waypoint)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(track.points[0].flags & TUNNEL != 0);
    assert!(track.points[1].flags & STATION != 0);
    assert_eq!(
        position(&track, 50.0).0.map(f32::to_bits),
        [150.0_f32, 200.0, 0.0].map(f32::to_bits)
    );
    // Pinned FindPosByPathDistance tests both ends strictly. Exact endpoints
    // retain its previous-point result rather than interpolating to the end.
    assert_eq!(position(&track, 0.0).0.map(f32::to_bits), [0_u32; 3]);
    assert_eq!(
        position(&track, 100.0).0.map(f32::to_bits),
        [100.0_f32, 200.0, 0.0].map(f32::to_bits)
    );
}

#[test]
fn held_station_counts_below_zero_then_resumes_with_native_push_start() {
    let mut game = game();
    let mut unit = fixture_type(Faction::Civilian, Kind::Vehicle);
    unit.name = "RailroadEngine".into();
    unit.railroad = Some(Arc::new(rules(true)));
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let id = game.spawn(kind, game.neutral_owner(), [200.0, 200.0], true);
    let state = game.entities[id].railroad.as_mut().unwrap();
    state.track = Some(straight_track());
    state.set(LOADED, true);
    state.conductor = Conductor::Wait;
    state.wait = 1;
    state.pull.distance = 200.0;
    game.set_railroad_held(id, true);
    game.update_railroad(id);
    game.update_railroad(id);
    assert_eq!(game.entities[id].railroad.as_ref().unwrap().wait, -1);
    assert!(matches!(
        game.entities[id].railroad.as_ref().unwrap().conductor,
        Conductor::Wait
    ));
    game.set_railroad_held(id, false);
    game.update_railroad(id);
    let state = game.entities[id].railroad.as_ref().unwrap();
    assert!(matches!(state.conductor, Conductor::Accelerate));
    assert_eq!(state.pull.speed.to_bits(), 0.05_f32.to_bits());
    assert!(
        game.presentation
            .object_sounds
            .iter()
            .any(|event| event.name == "TrainRunningLoop")
    );
}

#[test]
fn unhitched_carriages_keep_map_pose_and_never_load_a_track_themselves() {
    let mut game = game();
    let mut unit = fixture_type(Faction::Civilian, Kind::Vehicle);
    unit.name = "TrainCar".into();
    unit.railroad = Some(Arc::new(rules(false)));
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let id = game.spawn(kind, game.neutral_owner(), [300.0, 200.0], true);
    for _ in 0..4 {
        game.update_railroad(id);
    }
    assert_eq!(
        game.entities[id].position.map(f32::to_bits),
        [300.0_f32, 200.0].map(f32::to_bits)
    );
    assert!(game.entities[id].railroad.as_ref().unwrap().track.is_none());
    assert!(!game.entities[id].railroad.as_ref().unwrap().has(LOADED));
}

#[test]
fn clack_copies_previous_event_volume_before_updating_the_next_callback() {
    let mut game = game();
    let mut unit = fixture_type(Faction::Civilian, Kind::Vehicle);
    unit.name = "Engine".into();
    unit.railroad = Some(Arc::new(rules(true)));
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let id = game.spawn(kind, game.neutral_owner(), [200.0, 200.0], true);
    let state = game.entities[id].railroad.as_mut().unwrap();
    state.track = Some(straight_track());
    state.set(LOADED, true);
    state.pull.distance = 200.0;
    game.update_railroad(id);
    let first_speed = game.entities[id].railroad.as_ref().unwrap().pull.speed;
    let first = game
        .presentation
        .object_sounds
        .iter()
        .find(|event| event.name == "TrainClicketyClack")
        .unwrap();
    assert!(first.volume.is_none());
    assert!(matches!(first.action, Action::Play));
    game.presentation.object_sounds.clear();
    game.entities[id].railroad.as_mut().unwrap().pull.distance = 2300.0;
    game.update_railroad(id);
    let next = game
        .presentation
        .object_sounds
        .iter()
        .find(|event| event.name == "TrainClicketyClack")
        .unwrap();
    assert_eq!(
        next.volume.unwrap().to_bits(),
        (first_speed / 10.0).to_bits()
    );
}

#[test]
fn source_previous_waypoint_handles_delay_the_second_segment_edge() {
    let mut game = game();
    let mut unit = fixture_type(Faction::Civilian, Kind::Vehicle);
    unit.name = "EdgeEngine".into();
    unit.railroad = Some(Arc::new(rules(true)));
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let id = game.spawn(kind, game.neutral_owner(), [200.0, 200.0], true);
    let state = game.entities[id].railroad.as_mut().unwrap();
    state.track = Some(straight_track());
    state.set(LOADED, true);
    state.pull.distance = 200.0;
    game.update_railroad(id);
    let first = game
        .presentation
        .object_sounds
        .iter()
        .filter(|event| event.name == "TrainClicketyClack")
        .count();
    game.entities[id].railroad.as_mut().unwrap().pull.distance = 1300.0;
    game.update_railroad(id);
    assert_eq!(
        game.presentation
            .object_sounds
            .iter()
            .filter(|event| event.name == "TrainClicketyClack")
            .count(),
        first
    );
    game.entities[id].railroad.as_mut().unwrap().pull.distance = 2300.0;
    game.update_railroad(id);
    assert_eq!(
        game.presentation
            .object_sounds
            .iter()
            .filter(|event| event.name == "TrainClicketyClack")
            .count(),
        first + 1
    );
}

#[test]
fn tunnel_carriage_motion_preserves_roll_and_station_precedes_disembark() {
    let mut game = game();
    let mut unit = fixture_type(Faction::Civilian, Kind::Vehicle);
    unit.name = "TiltedEngine".into();
    unit.railroad = Some(Arc::new(rules(true)));
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let id = game.spawn(kind, game.neutral_owner(), [200.0, 200.0], true);
    let basis = [[1.0, 0.0, 0.0], [0.0, 0.8, -0.6], [0.0, 0.6, 0.8]];
    game.set_object_transform(id, [200.0, 200.0, 25.0], basis);
    let mut track = straight_track();
    let track_mut = Arc::get_mut(&mut track).unwrap();
    track_mut.points[0].flags |= TUNNEL;
    track_mut.points[2].flags |= STATION;
    track_mut.points[2].flags |= DISEMBARK;
    let state = game.entities[id].railroad.as_mut().unwrap();
    state.track = Some(track);
    state.set(LOADED, true);
    state.pull.distance = 200.0;
    game.update_railroad(id);
    assert_eq!(
        game.object_transform(id).1[2].map(f32::to_bits),
        basis[2].map(f32::to_bits)
    );
    assert_eq!(game.object_position(id)[2].to_bits(), 25.0_f32.to_bits());
    game.entities[id].railroad.as_mut().unwrap().pull.distance = 2300.0;
    game.update_railroad(id);
    let state = game.entities[id].railroad.as_ref().unwrap();
    assert!(matches!(state.conductor, Conductor::Brakes));
    assert!(!state.has(DISEMBARK));
}

#[test]
fn diagonal_track_normalizes_each_component_before_scaling_distance() {
    let mut first = waypoint(0, "first", 1.25, &[1]);
    first.position = [1.25, 3.5];
    let mut next = waypoint(1, "next", 4.25, &[]);
    next.position = [4.25, 10.5];
    let track = track(&[first, next], [1.25, 3.5, -0.5], |point| {
        if point[0].to_bits() == 1.25_f32.to_bits() {
            -0.5
        } else {
            1.5
        }
    })
    .unwrap();
    let (position, _) = position(&track, 5.1);
    assert_eq!(
        position.map(f32::to_bits),
        [0x404c_5bc8, 0x4100_8ae0, 0x3f4b_9f6a]
    );
}

//! Native P04 world proof through original placements and ordinary local sale.
mod ambient;
mod fire;
#[cfg(test)]
mod framing_tests;
mod view;
mod water;
use crate::{
    capture_framing,
    playtest::{CameraRig, Match},
    playtest_view::Capture,
    terrain::Terrain,
};
use bevy::prelude::*;
use generals_assets::map::{MapObject, MapValue};
use generals_sim::skirmish::{Faction, OpponentDifficulty, PlayerSlot};
use std::error::Error;

#[derive(Clone, Copy)]
pub enum Mode {
    Train,
    Float,
    Fountain,
    Crates,
    Water,
    Fire,
}
impl Mode {
    pub const fn map_name(self) -> &'static str {
        match self {
            Self::Train => "user-maps/p04 alpine observer/p04 alpine observer.map",
            Self::Float => "Maps\\Flash Effect\\Flash Effect.map",
            Self::Fountain => "Maps\\Tournament City\\Tournament City.map",
            Self::Crates => "user-maps/p04 seaside observer/p04 seaside observer.map",
            Self::Water => water::MAP,
            Self::Fire => fire::map_name(),
        }
    }
    pub const fn output(self) -> &'static str {
        match self {
            Self::Train => "output/p04-train-5-after.png",
            Self::Float => "output/p04-xp-3.png",
            Self::Fountain => "output/p04-statues.png",
            Self::Crates => "output/p04-static-scorch.png",
            Self::Water => "output/p04-water-lowered.png",
            Self::Fire => "output/p04-tree-fire-retired.png",
        }
    }
}

pub fn load_scene(
    world: &mut World,
    mode: Mode,
    objects: &[MapObject],
    terrain: &Terrain,
) -> Result<(), Box<dyn Error>> {
    if matches!(mode, Mode::Water) {
        world.insert_resource(water::Scene::load(objects)?);
    } else if !matches!(mode, Mode::Fire) {
        world.insert_resource(Scene::load(objects, terrain)?);
    }
    Ok(())
}

struct Placement {
    name: String,
    position: [f32; 3],
}
#[derive(Resource)]
pub struct Scene(Vec<Placement>, [f32; 2], Vec<crate::scorch::Mark>);
impl Scene {
    pub fn load(objects: &[MapObject], terrain: &Terrain) -> Result<Self, Box<dyn Error>> {
        Ok(Self(
            objects
                .iter()
                .filter(|object| {
                    matches!(
                        object.template.as_str(),
                        "BoatAsianFishing"
                            | "SmallLevelUpCrate"
                            | "Fountain1"
                            | "AncientSoldierStatue01"
                            | "AncientSoldierStatue02"
                            | "100DollarCrate"
                            | "1000DollarCrate"
                            | "SalvageCrate"
                    )
                })
                .map(|object| {
                    let mut position = object.position;
                    let ground_height =
                        terrain.sample(Vec2::new(position[0], position[1]) * 0.1) * 10.0;
                    position[2] += ground_height;
                    Placement {
                        name: object.template.clone(),
                        position,
                    }
                })
                .collect(),
            [
                f32::from(terrain.width) * 10.0,
                f32::from(terrain.height) * 10.0,
            ],
            objects
                .iter()
                .filter(|record| record.properties.contains_key("scorchType"))
                .map(|record| {
                    let Some(MapValue::Int(kind)) = record.properties.get("scorchType") else {
                        return Err("original scorch kind is not an integer".into());
                    };
                    let Some(MapValue::Real(radius)) = record.properties.get("objectRadius") else {
                        return Err("original scorch radius is not real".into());
                    };
                    Ok(crate::scorch::Mark {
                        position: record.position,
                        radius: *radius,
                        kind: *kind,
                    })
                })
                .collect::<Result<Vec<_>, Box<dyn Error>>>()?,
        ))
    }

    fn central_scorch(&self) -> Result<usize, Box<dyn Error>> {
        let center = Vec2::from_array(self.1) * 0.5;
        self.2
            .iter()
            .enumerate()
            .filter(|(_, mark)| mark.kind == 3 && mark.radius.to_bits() == 44.0_f32.to_bits())
            .min_by(|(_, a), (_, b)| {
                let distance = |mark: &crate::scorch::Mark| {
                    (Vec2::new(mark.position[0], mark.position[1]) - center).length_squared()
                };
                distance(a).total_cmp(&distance(b))
            })
            .map(|(index, _)| index)
            .ok_or_else(|| "original central Seaside scorch missing".into())
    }
}

enum Target {
    Actor(usize),
    Placed(usize),
    Scorch(usize),
}
const MONEY_IMAGES: [&str; 4] = [
    "p04-money-1.png",
    "p04-money-2.png",
    "p04-money-3.png",
    "p04-money-4.png",
];
const TRAIN_IMAGES: [[&str; 2]; 5] = [
    ["p04-train-1-before.png", "p04-train-1-after.png"],
    ["p04-train-2-before.png", "p04-train-2-after.png"],
    ["p04-train-3-before.png", "p04-train-3-after.png"],
    ["p04-train-4-before.png", "p04-train-4-after.png"],
    ["p04-train-5-before.png", "p04-train-5-after.png"],
];

struct Group {
    targets: Vec<Target>,
    image: &'static str,
}
enum Phase {
    FountainFog,
    FountainWait,
    FountainReveal,
    FountainClear,
    Approach,
    Sale,
    Observer,
    First,
    Resume,
    Second,
    Next,
    Done,
}
#[derive(Resource)]
struct Check {
    mode: Mode,
    groups: Vec<Group>,
    group: usize,
    phase: Phase,
    focus: [f32; 3],
    frame: u64,
    sample: Option<view::Sample>,
    fountain: Option<view::fountain::Scout>,
    started: Option<f64>,
    local_defeat_seen: bool,
}

pub fn prepare(app: &mut App, battle: &mut Match, mode: Mode) -> Result<(), Box<dyn Error>> {
    if matches!(mode, Mode::Water) {
        return water::prepare(app, battle);
    }
    if matches!(mode, Mode::Fire) {
        return fire::prepare(app, battle);
    }
    println!(
        "P04 world proof map={}: {}",
        mode.map_name(),
        if matches!(mode, Mode::Train | Mode::Crates) {
            "declared derived custom map with one authored third start; original placements and terrain retained"
        } else {
            "unchanged original map with three ordinary occupied slots"
        },
    );
    battle.start_slots(observer_slots(battle.simulation.neutral_owner()));
    if !battle.started || !(0..3).all(|owner| battle.simulation.player_active(owner)) {
        return Err("P04 world proof requires three ordinary occupied players".into());
    }
    if battle.simulation.allied(1, 2) {
        return Err("P04 world proof requires nonallied surviving opponents".into());
    }
    let scene = app.world().resource::<Scene>();
    let groups = groups(mode, scene, &battle.simulation)?;
    let fountain = if matches!(mode, Mode::Fountain) {
        Some(view::fountain::prepare(scene, battle)?)
    } else {
        None
    };
    let focus = fountain
        .as_ref()
        .map_or([0.0; 3], view::fountain::Scout::focus);
    let phase = if fountain.is_some() {
        Phase::FountainFog
    } else {
        Phase::Approach
    };

    app.insert_resource(Check {
        mode,
        groups,
        group: 0,
        phase,
        focus,
        frame: 0,
        sample: None,
        fountain,
        started: None,
        local_defeat_seen: false,
    });
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    Ok(())
}

fn groups(
    mode: Mode,
    scene: &Scene,
    game: &generals_sim::skirmish::Skirmish,
) -> Result<Vec<Group>, Box<dyn Error>> {
    let placed = |names: &[&str]| {
        scene
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| names.contains(&p.name.as_str()))
            .map(|(index, p)| {
                game.entities
                    .iter()
                    .enumerate()
                    .find(|(_, actor)| {
                        game.catalog[actor.type_index].name == p.name
                            && (Vec2::from_array(actor.position)
                                - Vec2::new(p.position[0], p.position[1]))
                            .length_squared()
                                < 1.0
                    })
                    .map_or(Target::Placed(index), |(id, _)| Target::Actor(id))
            })
            .collect::<Vec<_>>()
    };
    let result = match mode {
        Mode::Water | Mode::Fire => unreachable!("source-action captures have separate lifecycles"),
        Mode::Train => {
            let targets: Vec<_> = game
                .entities
                .iter()
                .enumerate()
                .filter(|(_, actor)| game.catalog[actor.type_index].railroad.is_some())
                .map(|(id, _)| Target::Actor(id))
                .collect();
            if (game.tick == 0 && targets.len() != 1) || (game.tick > 0 && targets.len() != 13) {
                return Err(format!(
                    "Alpine native engine/carriage count: {} rather than 13",
                    targets.len()
                )
                .into());
            }
            train_groups(targets)
        }
        Mode::Float => {
            let mut groups = vec![Group {
                targets: placed(&["BoatAsianFishing"]),
                image: "p04-boat-after.png",
            }];
            let mut crates = placed(&["SmallLevelUpCrate"]).into_iter();
            if crates.len() != 9 {
                return Err("Flash Effect must contain nine original SmallLevelUpCrates".into());
            }
            for image in ["p04-xp-1.png", "p04-xp-2.png", "p04-xp-3.png"] {
                groups.push(Group {
                    targets: crates.by_ref().take(3).collect(),
                    image,
                });
            }
            groups
        }
        Mode::Fountain => vec![
            Group {
                targets: placed(&["Fountain1"]),
                image: "p04-fountain-after.png",
            },
            Group {
                targets: placed(&["AncientSoldierStatue01", "AncientSoldierStatue02"]),
                image: "p04-statues.png",
            },
        ],
        Mode::Crates => {
            let mut groups = money_groups(placed(&["100DollarCrate", "1000DollarCrate"]))?;
            groups.extend([
                Group {
                    targets: placed(&["SalvageCrate"]),
                    image: "p04-salvage.png",
                },
                Group {
                    targets: vec![Target::Actor(ambient::target(game)?)],
                    image: ambient::IMAGE,
                },
                Group {
                    targets: vec![Target::Scorch(scene.central_scorch()?)],
                    image: "p04-static-scorch.png",
                },
            ]);
            groups
        }
    };
    if result.iter().any(|group| group.targets.is_empty()) {
        return Err("original P04 world placement missing".into());
    }
    Ok(result)
}

pub fn register(app: &mut App, mode: Mode) {
    if matches!(mode, Mode::Fire) {
        fire::register(app);
        return;
    }
    if matches!(mode, Mode::Water) {
        water::register(app);
        return;
    }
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
            .after(bevy::ui::UiSystems::PostLayout)
            .after(crate::source_material::mappers::update),
    );
}

fn observer_slots(capacity: usize) -> Vec<PlayerSlot> {
    (0..capacity)
        .map(|owner| {
            let faction = [Faction::Usa, Faction::China, Faction::Gla]
                .get(owner)
                .copied();
            let occupied = faction.is_some();
            PlayerSlot {
                faction,
                occupied,
                difficulty: (occupied && owner != 0).then_some(OpponentDifficulty::Easy),
                team: None,
                start: occupied.then_some(owner),
                color: occupied.then_some(owner),
            }
        })
        .collect()
}

fn train_capture_ready(
    groups: &[Group],
    extent: [f32; 2],
    game: &generals_sim::skirmish::Skirmish,
) -> bool {
    groups
        .iter()
        .flat_map(|group| &group.targets)
        .all(|target| {
            let Target::Actor(id) = target else {
                unreachable!("train groups contain original actors")
            };
            let position = game.object_position(*id);
            (0..2).all(|axis| position[axis] > 100.0 && position[axis] < extent[axis] - 100.0)
                && game.visible_to(0, *id)
        })
}

fn money_groups(targets: Vec<Target>) -> Result<Vec<Group>, Box<dyn Error>> {
    if targets.len() != MONEY_IMAGES.len() {
        return Err("Seaside must contain four original money crates".into());
    }
    Ok(targets
        .into_iter()
        .zip(MONEY_IMAGES)
        .map(|(target, image)| Group {
            targets: vec![target],
            image,
        })
        .collect())
}

fn train_groups(targets: Vec<Target>) -> Vec<Group> {
    let mut targets = targets.into_iter();
    let mut groups = Vec::new();
    for [_, image] in TRAIN_IMAGES {
        let targets: Vec<_> = targets.by_ref().take(3).collect();
        if targets.is_empty() {
            break;
        }
        groups.push(Group { targets, image });
    }
    groups
}

fn target_position(target: &Target, scene: &Scene, battle: &Match) -> [f32; 3] {
    match *target {
        Target::Actor(id) => battle.simulation.object_position(id),
        Target::Placed(index) => scene.0[index].position,
        Target::Scorch(index) => {
            let [x, y, _] = scene.2[index].position;
            [x, y, battle.simulation.ground_height([x, y])]
        }
    }
}
fn focus(check: &Check, scene: &Scene, battle: &Match) -> [f32; 3] {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for target in &check.groups[check.group].targets {
        for (axis, value) in target_position(target, scene, battle)
            .into_iter()
            .enumerate()
        {
            low[axis] = low[axis].min(value);
            high[axis] = high[axis].max(value);
        }
    }
    std::array::from_fn(|axis| {
        let sum = low[axis] + high[axis];
        sum / 2.0
    })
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
        > 240.0
    {
        error!(
            "P04 world capture timeout group={} tick={}",
            check.group, battle.simulation.tick
        );
        exit.write(AppExit::error());
        check.phase = Phase::Done;
        return;
    }
    if let Err(error) = progress(&mut check, scene, &mut battle, &mut time, capture) {
        error!("P04 world capture: {error}");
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
    if battle.simulation.ended_at.is_some()
        || battle.simulation.end_game_at.is_some()
        || !battle.simulation.player_active(1)
        || !battle.simulation.player_active(2)
        || battle.simulation.allied(1, 2)
    {
        return Err("P04 world proof lost its ongoing ordinary opponent match".into());
    }
    if view::fountain::progress(check, battle, time, capture)? {
        return Ok(());
    }
    if matches!(check.mode, Mode::Train)
        && battle.simulation.entities.iter().any(|actor| {
            battle.simulation.catalog[actor.type_index]
                .railroad
                .is_some()
                && (!actor.alive() || actor.health.to_bits() != actor.max_health.to_bits())
        })
    {
        return Err("original train was damaged before completing its native captures".into());
    }
    match check.phase {
        Phase::Approach => {
            if matches!(check.mode, Mode::Train) {
                if battle.simulation.tick == 0 {
                    return Ok(());
                }
                check.groups = groups(check.mode, scene, &battle.simulation)?;
            }
            check.focus = focus(check, scene, battle);
            let extent = [[0.0; 2], scene.1];
            let inside = check
                .groups
                .iter()
                .flat_map(|group| &group.targets)
                .all(|target| {
                    let p = target_position(target, scene, battle);
                    (0..2).all(|axis| {
                        p[axis] > extent[0][axis] + 100.0 && p[axis] < extent[1][axis] - 100.0
                    })
                });
            if battle.simulation.tick < 60 || matches!(check.mode, Mode::Train) && !inside {
                return Ok(());
            }
            let structures: Vec<_> = (0..battle.simulation.entities.len())
                .filter(|&id| battle.simulation.can_sell(0, id))
                .collect();
            if structures.is_empty() {
                return Err("world observer preparation has no sellable human structure".into());
            }
            for id in structures {
                battle.simulation.sell(0, id)?;
            }
            check.phase = Phase::Sale;
        }
        Phase::Sale if battle.simulation.defeated[0] => {
            // Victory reveals cells after the frame's object visibility update.
            // Keep ordinary simulation running until those objects see the reveal.
            if check.groups.iter().flat_map(|group| &group.targets).any(|target| {
                matches!(target, Target::Actor(id) if !battle.simulation.visible_to(0, *id))
            }) {
                return Ok(());
            }
            check.phase = Phase::Observer;
        }
        Phase::Resume if capture.ready_for_scenario() => {
            time.unpause();
            check.phase = Phase::Second;
        }
        Phase::Second => {
            check.focus = focus(check, scene, battle);
            if battle.simulation.tick >= check.frame + 30 {
                time.pause();
            }
        }
        Phase::Next if capture.ready_for_scenario() => {
            check.group += 1;
            check.focus = focus(check, scene, battle);
            check.phase = Phase::First;
        }
        _ => {}
    }
    Ok(())
}
fn frame(check: Res<Check>, terrain: Res<Terrain>, mut camera: ResMut<CameraRig>) {
    let check = check.into_inner();
    let terrain = terrain.into_inner();
    // Original maximum zoom and original pitch/yaw; never alter camera settings.
    camera.distance = camera.settings.max_height;
    capture_framing::focus_on(&mut camera, terrain, check.focus);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[ignore = "requires original game installation"]
    #[test]
    fn world_capture_sale_is_local_defeat_with_two_surviving_opponents() {
        let root = generals_assets::game_root().unwrap();
        let assets = crate::content_overlay::assets(&root, None).unwrap();
        for mode in [Mode::Train, Mode::Float, Mode::Fountain, Mode::Crates] {
            let path = mode.map_name();
            let map =
                generals_assets::map::MapData::parse(&assets.read(path).unwrap().bytes).unwrap();
            let rules = crate::opponent_data::load(&assets, &map).unwrap();
            let fixture = crate::playtest::map_fixture::Fixture::load(&root, path).unwrap();
            let mut game = fixture.into_simulation().unwrap();
            game.configure_opponent(rules, 1, OpponentDifficulty::Easy)
                .unwrap();
            game.reset_slots(observer_slots(game.neutral_owner()))
                .unwrap();
            assert_eq!(game.slots.len(), game.neutral_owner());
            assert_eq!(game.slots.iter().filter(|slot| slot.occupied).count(), 3);
            for owner in 3..game.slots.len() {
                let slot = &game.slots[owner];
                assert!(!game.player_active(owner));
                assert!(slot.faction.is_none() && slot.difficulty.is_none());
                assert!(slot.team.is_none() && slot.start.is_none() && slot.color.is_none());
            }
            let structures: Vec<_> = (0..game.entities.len())
                .filter(|&id| game.can_sell(0, id))
                .collect();
            assert!(!structures.is_empty());
            for id in structures {
                game.sell(0, id).unwrap();
            }
            for _ in 0..1200 {
                if game.defeated[0] {
                    break;
                }
                game.step();
            }
            assert!(game.defeated[0], "ordinary sale failed on {path}");
            for _ in 0..120 {
                assert!(
                    game.player_active(1) && game.player_active(2),
                    "opponents stopped on {path}"
                );
                assert!(!game.allied(1, 2));
                assert!(
                    game.ended_at.is_none() && game.end_game_at.is_none(),
                    "local defeat ended {path}"
                );
                game.step();
            }
        }
    }

    #[ignore = "requires original game installation"]
    #[test]
    fn train_observer_waits_for_revealed_interior_after_banner_expiry() {
        let root = generals_assets::game_root().unwrap();
        let path = Mode::Train.map_name();
        let assets = crate::content_overlay::assets(&root, None).unwrap();
        let map = generals_assets::map::MapData::parse(&assets.read(path).unwrap().bytes).unwrap();
        let rules = crate::opponent_data::load(&assets, &map).unwrap();
        let fixture = crate::playtest::map_fixture::Fixture::load(&root, path).unwrap();
        let scene = Scene::load(&map.objects, fixture.terrain()).unwrap();
        let mut game = fixture.into_simulation().unwrap();
        game.configure_opponent(rules, 1, OpponentDifficulty::Easy)
            .unwrap();
        game.reset_slots(observer_slots(game.neutral_owner()))
            .unwrap();
        game.step();
        let groups = groups(Mode::Train, &scene, &game).unwrap();
        let train: Vec<_> = groups
            .iter()
            .flat_map(|group| &group.targets)
            .map(|target| {
                let Target::Actor(id) = target else {
                    unreachable!()
                };
                *id
            })
            .collect();
        assert_eq!(train.len(), 13);
        while game.tick < 4_143 {
            if train.iter().all(|&id| {
                let p = game.object_position(id);
                (0..2).all(|axis| p[axis] > 100.0 && p[axis] < scene.1[axis] - 100.0)
            }) {
                break;
            }
            game.step();
        }
        assert!(
            game.tick < 1_008,
            "train did not enter before the recorded banner expiry"
        );
        let structures: Vec<_> = (0..game.entities.len())
            .filter(|&id| game.can_sell(0, id))
            .collect();
        assert!(!structures.is_empty());
        for id in structures {
            game.sell(0, id).unwrap();
        }
        // The failed native run expired its actual local-defeat banner here.
        // The train has moved beyond the allocated shroud grid by this frame.
        while game.tick < 1_008 {
            game.step();
        }
        assert!(game.defeated[0]);
        assert!(game.ended_at.is_none() && game.end_game_at.is_none());
        assert!(matches!(
            game.visibility_cell(0, [1200.0, 1200.0]),
            generals_sim::skirmish::visibility::Status::Clear
        ));
        assert!(train.iter().any(|&id| matches!(
            game.visibility_status(0, id),
            generals_sim::skirmish::visibility::Status::Shrouded
        )));
        assert!(!train_capture_ready(&groups, scene.1, &game));
        let blocked_frame = game.tick;
        while game.tick < 4_143 && !train_capture_ready(&groups, scene.1, &game) {
            let previous = game.tick;
            game.step();
            assert!(game.tick > previous);
        }
        assert!(game.tick > blocked_frame);
        assert!(train_capture_ready(&groups, scene.1, &game));
        assert!(game.player_active(1) && game.player_active(2));
        assert!(game.ended_at.is_none() && game.end_game_at.is_none());
        for id in train {
            assert_eq!(
                game.entities[id].health.to_bits(),
                game.entities[id].max_health.to_bits()
            );
        }
    }

    #[test]
    fn train_capture_groups_cover_the_original_thirteen_car_consist_once() {
        let groups = train_groups((0..13).map(Target::Actor).collect());
        assert_eq!(groups.len(), 5);
        assert_eq!(
            groups
                .iter()
                .map(|group| group.targets.len())
                .collect::<Vec<_>>(),
            [3, 3, 3, 3, 1]
        );
        let ids: Vec<_> = groups
            .iter()
            .flat_map(|group| &group.targets)
            .map(|target| {
                let Target::Actor(id) = target else {
                    panic!("train target must be its original actor")
                };
                *id
            })
            .collect();
        assert_eq!(ids, (0..13).collect::<Vec<_>>());
        for (group, images) in groups.iter().zip(TRAIN_IMAGES) {
            assert_eq!(group.image, images[1]);
        }
        assert_eq!(Mode::Train.output(), "output/p04-train-5-after.png");
    }
}

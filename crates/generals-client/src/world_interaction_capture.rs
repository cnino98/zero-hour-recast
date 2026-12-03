//! Native world proof through original placements and ordinary local sale.
#[cfg(local_validation)]
mod ambient {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_interaction_capture/ambient.rs"
    ));
}
#[cfg(local_validation)]
mod fire {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_interaction_capture/fire.rs"
    ));
}
#[cfg(test)]
#[cfg(local_validation)]
mod framing_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_interaction_capture/framing_tests.rs"
    ));
}
mod view;
#[cfg(local_validation)]
mod water {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_interaction_capture/water.rs"
    ));
}
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub enum Mode {
    Train,
    Float,
    #[cfg(local_validation)]
    Fountain,
    #[cfg(local_validation)]
    Crates,
    #[cfg(local_validation)]
    Water,
    #[cfg(local_validation)]
    Fire,
}
impl Mode {
    #[cfg(local_validation)]
    pub const fn map_name(self) -> &'static str {
        match self {
            Self::Train => "user-maps/alpine observer/alpine observer.map",
            Self::Float => "Maps\\Flash Effect\\Flash Effect.map",
            #[cfg(local_validation)]
            Self::Fountain => "Maps\\Tournament City\\Tournament City.map",
            #[cfg(local_validation)]
            Self::Crates => "user-maps/seaside observer/seaside observer.map",
            #[cfg(local_validation)]
            Self::Water => water::MAP,
            #[cfg(local_validation)]
            Self::Fire => fire::map_name(),
        }
    }
    pub const fn output(self) -> &'static str {
        match self {
            Self::Train => "output/world-train-5-after.png",
            Self::Float => "output/world-xp-3.png",
            #[cfg(local_validation)]
            Self::Fountain => "output/world-statues.png",
            #[cfg(local_validation)]
            Self::Crates => "output/world-static-scorch.png",
            #[cfg(local_validation)]
            Self::Water => "output/world-water-lowered.png",
            #[cfg(local_validation)]
            Self::Fire => "output/world-tree-fire-retired.png",
        }
    }
}

enum Target {
    Actor(usize),
    #[cfg(local_validation)]
    Placed(usize),
    #[cfg(local_validation)]
    Scorch(usize),
}
#[cfg(local_validation)]
const MONEY_IMAGES: [&str; 4] = [
    "world-money-1.png",
    "world-money-2.png",
    "world-money-3.png",
    "world-money-4.png",
];
const TRAIN_IMAGES: [[&str; 2]; 5] = [
    ["world-train-1-before.png", "world-train-1-after.png"],
    ["world-train-2-before.png", "world-train-2-after.png"],
    ["world-train-3-before.png", "world-train-3-after.png"],
    ["world-train-4-before.png", "world-train-4-after.png"],
    ["world-train-5-before.png", "world-train-5-after.png"],
];

struct Group {
    targets: Vec<Target>,
    image: &'static str,
}
enum Phase {
    #[cfg(local_validation)]
    FountainFog,
    #[cfg(local_validation)]
    FountainWait,
    #[cfg(local_validation)]
    FountainReveal,
    #[cfg(local_validation)]
    FountainClear,
    #[cfg(local_validation)]
    Approach,
    #[cfg(local_validation)]
    Sale,
    #[cfg(local_validation)]
    Observer,
    #[cfg(local_validation)]
    First,
    #[cfg(local_validation)]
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
    #[cfg(local_validation)]
    focus: [f32; 3],
    #[cfg(local_validation)]
    frame: u64,
    sample: Option<view::Sample>,
    #[cfg(local_validation)]
    fountain: Option<view::fountain::Scout>,
    #[cfg(local_validation)]
    started: Option<f64>,
    #[cfg(local_validation)]
    local_defeat_seen: bool,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_interaction_capture/installed_world_capture_sale_is_local_defeat_with_two_surviving_opponents.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_interaction_capture/installed_train_observer_waits_for_revealed_interior_after_banner_expiry.rs"
    ));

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
            .map(|target| match target {
                Target::Actor(id) => *id,
                #[cfg(local_validation)]
                _ => panic!("train target must be its original actor"),
            })
            .collect();
        assert_eq!(ids, (0..13).collect::<Vec<_>>());
        for (group, images) in groups.iter().zip(TRAIN_IMAGES) {
            assert_eq!(group.image, images[1]);
        }
        assert_eq!(Mode::Train.output(), "output/world-train-5-after.png");
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/world_interaction_driver.rs"
));

use super::*;
use crate::model_animation::data::{Draw, parse};
use generals_assets::{content, virtual_assets::Asset};

fn draw() -> Draw {
    let source = "Object Item\nDraw=W3DModelDraw Tag\nIgnoreConditionStates=SNOW CUSTOM_IGNORED\nDefaultConditionState\nModel=BASE\nEnd\nConditionState=MOVING\nModel=MOVE\nEnd\nAliasConditionState=MOVING DAMAGED\nConditionState=MOVING SNOW\nModel=EXTRA\nEnd\nConditionState=CUSTOM_USER DISABLED\nModel=CUSTOM\nEnd\nConditionState=MOVING\nModel=TIE\nEnd\nTransitionState=FROM TO\nModel=TRANSITION\nEnd\nEnd\nEnd\n";
    let file = content::scan(Asset {
        path: "flags.ini".into(),
        origin: "condition cache regression".into(),
        bytes: source.as_bytes().to_vec(),
    })
    .unwrap();
    parse(&file.declarations[0].lines).unwrap()
}

fn old_select(draw: &Draw, input: &BTreeSet<String>) -> usize {
    let (mut best, mut best_yes, mut best_extra) = (0, 0, usize::MAX);
    for (index, state) in draw.states.iter().enumerate() {
        if state.transition.is_some() {
            continue;
        }
        for flags in state.conditions.iter().rev() {
            let yes = flags
                .iter()
                .filter(|flag| input.contains(*flag) && !draw.ignored.contains(*flag))
                .count();
            let extra = flags.len() - yes;
            if yes > best_yes || (yes >= best_yes && extra < best_extra) {
                best = index;
                best_yes = yes;
                best_extra = extra;
            }
        }
    }
    best
}

#[test]
fn compact_cached_and_legacy_selections_equal_old_string_oracle() {
    let draw = draw();
    let names = [
        "MOVING",
        "DAMAGED",
        "SNOW",
        "CUSTOM_USER",
        "DISABLED",
        "CUSTOM_IGNORED",
        "UNKNOWN",
        "FIRING_A",
    ];
    for mask in 0..1_usize << names.len() {
        let input: BTreeSet<_> = names
            .iter()
            .enumerate()
            .filter(|(bit, _)| mask & (1 << bit) != 0)
            .map(|(_, name)| (*name).to_owned())
            .collect();
        let expected = old_select(&draw, &input);
        let compact = ModelFlags::from_set(&input);
        assert_eq!(draw.select_compact(&compact), expected);
        assert_eq!(draw.select(&input), expected);
        assert_eq!(draw.select_compact(&compact), expected);
    }
}

#[test]
fn unchanged_and_ignored_flags_share_source_cache_and_rebuild_drops_old_matches() {
    let mut draw = draw();
    let moving = ModelFlags::from_set(&BTreeSet::from(["MOVING".into()]));
    assert_eq!(
        draw.select_compact(&moving),
        old_select(&draw, &moving.to_set())
    );
    assert_eq!(draw.selection.lock().unwrap().matches.len(), 1);
    let mut ignored_change = moving.clone();
    ignored_change.insert("SNOW");
    ignored_change.insert("CUSTOM_IGNORED");
    assert_eq!(
        draw.select_compact(&ignored_change),
        draw.select_compact(&moving)
    );
    assert_eq!(draw.selection.lock().unwrap().matches.len(), 1);
    let mut changed = moving.clone();
    changed.insert("DAMAGED");
    draw.select_compact(&changed);
    assert_eq!(draw.selection.lock().unwrap().matches.len(), 2);
    draw.states[1].conditions = vec![BTreeSet::from(["UNKNOWN".into()])];
    draw.rebuild_selection();
    assert!(draw.selection.lock().unwrap().matches.is_empty());
    assert_eq!(
        draw.select_compact(&moving),
        old_select(&draw, &moving.to_set())
    );
    // World-draw loading replaces the selected state's index with zero.
    let state = draw.states.remove(4);
    draw.states = vec![state];
    draw.rebuild_selection();
    assert_eq!(draw.select_compact(&moving), 0);
    assert_eq!(draw.selection.lock().unwrap().matches.len(), 1);
}

#[test]
fn cache_instances_do_not_alias_identical_inputs_for_different_draws() {
    let first = draw();
    let mut second = draw();
    second.states.swap(0, 1);
    second.rebuild_selection();
    let input = ModelFlags::from_set(&BTreeSet::from(["MOVING".into()]));
    assert_eq!(first.select_compact(&input), 1);
    assert_eq!(second.select_compact(&input), 0);
}

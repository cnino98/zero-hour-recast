//! Native ModelState.h / BitFlags.cpp saved condition bits, SH 2bfaea60.
use std::collections::BTreeSet;

// Clone stores source SparseMatchFinder keys; ordered comparison indexes that cache.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModelFlags {
    bits: u128,
    extra: BTreeSet<String>,
}

// DISABLED is the port's existing power-policy condition, not a native saved bit.
const DISABLED: u128 = 1 << 127;
const NATIVE_FLAGS: [(&str, u128); 117] = [
    ("ACTIVELY_BEING_CONSTRUCTED", 1 << 53),
    ("ACTIVELY_CONSTRUCTING", 1 << 56),
    ("AFLAME", 1 << 61),
    ("ARMED", 1 << 81),
    ("ARMORSET_CRATEUPGRADE_ONE", 1 << 112),
    ("ARMORSET_CRATEUPGRADE_TWO", 1 << 113),
    ("ATTACKING", 1 << 34),
    ("AWAITING_CONSTRUCTION", 1 << 51),
    ("BACKCRUSHED", 1 << 2),
    ("BETWEEN_FIRING_SHOTS_A", 1 << 37),
    ("BETWEEN_FIRING_SHOTS_B", 1 << 41),
    ("BETWEEN_FIRING_SHOTS_C", 1 << 45),
    ("BURNED", 1 << 63),
    ("CAPTURED", 1 << 88),
    ("CARRYING", 1 << 68),
    ("CENTER_TO_LEFT", 1 << 96),
    ("CENTER_TO_RIGHT", 1 << 98),
    ("CLIMBING", 1 << 78),
    ("CONSTRUCTION_COMPLETE", 1 << 57),
    ("CONTINUOUS_FIRE_FAST", 1 << 86),
    ("CONTINUOUS_FIRE_MEAN", 1 << 85),
    ("CONTINUOUS_FIRE_SLOW", 1 << 84),
    ("DAMAGED", 1 << 3),
    ("DEPLOYED", 1 << 75),
    ("DISGUISED", 1 << 116),
    ("DOCKING", 1 << 64),
    ("DOCKING_ACTIVE", 1 << 66),
    ("DOCKING_BEGINNING", 1 << 65),
    ("DOCKING_ENDING", 1 << 67),
    ("DOOR_1_CLOSING", 1 << 19),
    ("DOOR_1_OPENING", 1 << 18),
    ("DOOR_1_WAITING_OPEN", 1 << 20),
    ("DOOR_1_WAITING_TO_CLOSE", 1 << 21),
    ("DOOR_2_CLOSING", 1 << 23),
    ("DOOR_2_OPENING", 1 << 22),
    ("DOOR_2_WAITING_OPEN", 1 << 24),
    ("DOOR_2_WAITING_TO_CLOSE", 1 << 25),
    ("DOOR_3_CLOSING", 1 << 27),
    ("DOOR_3_OPENING", 1 << 26),
    ("DOOR_3_WAITING_OPEN", 1 << 28),
    ("DOOR_3_WAITING_TO_CLOSE", 1 << 29),
    ("DOOR_4_CLOSING", 1 << 31),
    ("DOOR_4_OPENING", 1 << 30),
    ("DOOR_4_WAITING_OPEN", 1 << 32),
    ("DOOR_4_WAITING_TO_CLOSE", 1 << 33),
    ("DYING", 1 << 50),
    ("ENEMYNEAR", 1 << 11),
    ("EXPLODED_BOUNCING", 1 << 90),
    ("EXPLODED_FLAILING", 1 << 89),
    ("FIRING_A", 1 << 36),
    ("FIRING_B", 1 << 40),
    ("FIRING_C", 1 << 44),
    ("FLOODED", 1 << 69),
    ("FREEFALL", 1 << 55),
    ("FRONTCRUSHED", 1 << 1),
    ("GARRISONED", 1 << 10),
    ("JAMMED", 1 << 111),
    ("JETAFTERBURNER", 1 << 71),
    ("JETEXHAUST", 1 << 72),
    ("LEFT_TO_CENTER", 1 << 97),
    ("LOADED", 1 << 70),
    ("MOVING", 1 << 49),
    ("NIGHT", 1 << 7),
    ("OVER_WATER", 1 << 76),
    ("PACKING", 1 << 73),
    ("PANICKING", 1 << 60),
    ("PARACHUTING", 1 << 9),
    ("PARTIALLY_CONSTRUCTED", 1 << 52),
    ("POST_COLLAPSE", 1 << 48),
    ("POWER_PLANT_UPGRADED", 1 << 77),
    ("POWER_PLANT_UPGRADING", 1 << 82),
    ("PREATTACK_A", 1 << 35),
    ("PREATTACK_B", 1 << 39),
    ("PREATTACK_C", 1 << 43),
    ("PREORDER", 1 << 95),
    ("PRONE", 1 << 54),
    ("RADAR_EXTENDING", 1 << 58),
    ("RADAR_UPGRADED", 1 << 59),
    ("RAISING_FLAG", 1 << 87),
    ("RAPPELLING", 1 << 80),
    ("REALLYDAMAGED", 1 << 4),
    ("RELOADING_A", 1 << 38),
    ("RELOADING_B", 1 << 42),
    ("RELOADING_C", 1 << 46),
    ("RIDER1", 1 << 100),
    ("RIDER2", 1 << 101),
    ("RIDER3", 1 << 102),
    ("RIDER4", 1 << 103),
    ("RIDER5", 1 << 104),
    ("RIDER6", 1 << 105),
    ("RIDER7", 1 << 106),
    ("RIDER8", 1 << 107),
    ("RIGHT_TO_CENTER", 1 << 99),
    ("RUBBLE", 1 << 5),
    ("SECOND_LIFE", 1 << 110),
    ("SMOLDERING", 1 << 62),
    ("SNOW", 1 << 8),
    ("SOLD", 1 << 79),
    ("SPECIAL_CHEERING", 1 << 83),
    ("SPECIAL_DAMAGED", 1 << 6),
    ("SPLATTED", 1 << 91),
    ("STUNNED", 1 << 109),
    ("STUNNED_FLAILING", 1 << 108),
    ("TOPPLED", 1 << 0),
    ("TURRET_ROTATE", 1 << 47),
    ("UNPACKING", 1 << 74),
    ("USER_1", 1 << 114),
    ("USER_2", 1 << 115),
    ("USING_WEAPON_A", 1 << 92),
    ("USING_WEAPON_B", 1 << 93),
    ("USING_WEAPON_C", 1 << 94),
    ("WEAPONSET_CRATEUPGRADE_ONE", 1 << 15),
    ("WEAPONSET_CRATEUPGRADE_TWO", 1 << 16),
    ("WEAPONSET_ELITE", 1 << 13),
    ("WEAPONSET_HERO", 1 << 14),
    ("WEAPONSET_PLAYER_UPGRADE", 1 << 17),
    ("WEAPONSET_VETERAN", 1 << 12),
];

fn bit(name: &str) -> Option<u128> {
    if name == "DISABLED" {
        return Some(DISABLED);
    }
    NATIVE_FLAGS
        .binary_search_by(|(candidate, _)| candidate.cmp(&name))
        .ok()
        .map(|index| NATIVE_FLAGS[index].1)
}

impl ModelFlags {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bits: 0,
            extra: BTreeSet::new(),
        }
    }

    #[must_use]
    pub fn from_set(names: &BTreeSet<String>) -> Self {
        let mut result = Self::new();
        for name in names {
            result.insert(name);
        }
        result
    }

    pub fn insert(&mut self, name: &str) {
        if let Some(flag) = bit(name) {
            self.bits |= flag;
        } else {
            self.extra.insert(name.to_owned());
        }
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        bit(name).map_or_else(|| self.extra.contains(name), |flag| self.bits & flag != 0)
    }

    #[must_use]
    pub fn to_set(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<_> = NATIVE_FLAGS
            .iter()
            .filter(|entry| self.bits & entry.1 != 0)
            .map(|(name, _)| (*name).to_owned())
            .collect();
        if self.bits & DISABLED != 0 {
            names.insert("DISABLED".into());
        }
        names.extend(self.extra.iter().cloned());
        names
    }

    #[must_use]
    pub fn without(&self, ignored: &Self) -> Self {
        Self {
            bits: self.bits & !ignored.bits,
            extra: self.extra.difference(&ignored.extra).cloned().collect(),
        }
    }

    #[must_use]
    pub fn count(&self) -> usize {
        // A u128 population count is at most 128, so its low byte is exact.
        usize::from(self.bits.count_ones().to_le_bytes()[0]) + self.extra.len()
    }

    #[must_use]
    pub fn intersection_count(&self, other: &Self) -> usize {
        // The intersection also contains at most 128 native/synthetic bits.
        usize::from((self.bits & other.bits).count_ones().to_le_bytes()[0])
            + self.extra.intersection(&other.extra).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_bits_and_custom_names_round_trip_without_known_flag_extras() {
        let mut flags = ModelFlags::new();
        for &(name, bit) in &NATIVE_FLAGS {
            assert!(!flags.contains(name));
            flags.insert(name);
            assert!(flags.contains(name));
            assert_ne!(flags.bits & bit, 0);
        }
        assert_eq!(flags.count(), 117);
        assert!(flags.extra.is_empty());
        assert_eq!(flags.bits, (1_u128 << 117) - 1);
        flags.insert("DISABLED");
        flags.insert("Custom_Upgrade");
        flags.insert("Custom_Upgrade");
        assert_eq!(flags.count(), 119);
        assert_eq!(flags.extra.len(), 1);
        assert!(flags.contains("Custom_Upgrade"));
        assert!(!flags.contains("CUSTOM_UPGRADE"));
        assert!(ModelFlags::from_set(&flags.to_set()) == flags);
        let names: Vec<_> = flags.to_set().into_iter().collect();
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn exact_mask_subtraction_and_intersection_preserve_unknown_flags() {
        let source = BTreeSet::from([
            "SNOW".into(),
            "MOVING".into(),
            "CUSTOM".into(),
            "DISABLED".into(),
        ]);
        let flags = ModelFlags::from_set(&source);
        let ignored = ModelFlags::from_set(&BTreeSet::from(["SNOW".into(), "CUSTOM".into()]));
        let active = flags.without(&ignored);
        assert_eq!(
            active.to_set(),
            BTreeSet::from(["DISABLED".into(), "MOVING".into()])
        );
        assert_eq!(active.intersection_count(&flags), 2);
        assert_eq!(active.intersection_count(&ignored), 0);
        assert_eq!(flags.to_set(), source);
    }
}

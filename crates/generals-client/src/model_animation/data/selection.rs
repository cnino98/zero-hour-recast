//! SH `SparseMatchFinder` caches successful matches per ignored-condition-masked key.
use super::State;
use generals_sim::skirmish::ModelFlags;
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::model_animation) struct Selection {
    aliases: Option<Vec<Vec<ModelFlags>>>,
    ignored: ModelFlags,
    matches: BTreeMap<ModelFlags, usize>,
}

impl Selection {
    // Const initialization keeps asset-free playback fixtures independent of loading.
    pub(in crate::model_animation) const fn new() -> Self {
        Self {
            aliases: None,
            ignored: ModelFlags::new(),
            matches: BTreeMap::new(),
        }
    }

    pub(super) fn compile(states: &[State], ignored: &BTreeSet<String>) -> Self {
        let mut compiled = Self::new();
        compiled.aliases = Some(
            states
                .iter()
                .map(|state| {
                    if state.transition.is_some() {
                        Vec::new()
                    } else {
                        state.conditions.iter().map(ModelFlags::from_set).collect()
                    }
                })
                .collect(),
        );
        compiled.ignored = ModelFlags::from_set(ignored);
        compiled
    }

    pub(super) fn select(
        &mut self,
        states: &[State],
        ignored: &BTreeSet<String>,
        conditions: &ModelFlags,
    ) -> usize {
        if self.aliases.is_none() {
            *self = Self::compile(states, ignored);
        }
        let conditions = conditions.without(&self.ignored);
        if let Some(&index) = self.matches.get(&conditions) {
            return index;
        }
        let mut best = 0;
        let mut best_yes = 0;
        let mut best_extra = usize::MAX;
        for (index, aliases) in self
            .aliases
            .as_ref()
            .expect("compiled model conditions")
            .iter()
            .enumerate()
        {
            for flags in aliases.iter().rev() {
                let yes = flags.intersection_count(&conditions);
                let extra = flags.count() - yes;
                if yes > best_yes || (yes >= best_yes && extra < best_extra) {
                    best = index;
                    best_yes = yes;
                    best_extra = extra;
                }
            }
        }
        self.matches.insert(conditions, best);
        best
    }
}

#[cfg(test)]
mod tests;

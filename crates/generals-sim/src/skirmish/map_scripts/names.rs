//! `ScriptEngine` named-object cache, including displaced names and the dynamic
//! binding used while an attached script is executing.
use crate::skirmish::Skirmish;
use std::collections::{BTreeMap, BTreeSet};

const THIS_OBJECT: &str = "<This Object>";

/// Field order is part of the version 2 save and authoritative digest.
#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct ObjectNames {
    bound: BTreeMap<String, usize>,
    removed: BTreeSet<String>,
}

impl ObjectNames {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            bound: BTreeMap::new(),
            removed: BTreeSet::new(),
        }
    }

    pub(in crate::skirmish) fn clear(&mut self) {
        self.bound.clear();
        self.removed.clear();
    }

    pub(in crate::skirmish) fn bind(&mut self, name: String, id: usize) {
        self.bound.insert(name, id);
    }

    pub(in crate::skirmish) fn get(&self, name: &str) -> Option<&usize> {
        self.bound.get(name)
    }

    pub(in crate::skirmish) fn valid_for(&self, entity_count: usize) -> bool {
        self.bound.values().all(|&id| id < entity_count)
    }

    pub(super) fn enter_script(&mut self, id: usize) -> Option<usize> {
        self.bound.insert(THIS_OBJECT.into(), id)
    }

    pub(super) fn leave_script(&mut self, previous: Option<usize>) {
        if let Some(id) = previous {
            self.bind(THIS_OBJECT.into(), id);
        } else {
            self.unbind(THIS_OBJECT);
        }
    }

    pub(in crate::skirmish) fn unbind(&mut self, name: &str) {
        self.bound.remove(name);
    }

    /// `ScriptEngine::transferObjectName` retains the displaced name's null entry.
    pub(in crate::skirmish) fn transfer(&mut self, actor: usize, target: usize) {
        let Some(name) = self
            .bound
            .iter()
            .find_map(|(name, &id)| (id == actor).then(|| name.clone()))
        else {
            // An unnamed entering unit leaves the vehicle's own name unchanged.
            return;
        };
        let displaced: Vec<_> = self
            .bound
            .iter()
            .filter(|(_, id)| **id == target)
            .map(|(name, _)| name.clone())
            .collect();
        for previous in displaced {
            self.bound.remove(&previous);
            self.removed.insert(previous);
        }
        self.removed.remove(&name);
        self.bound.insert(name, target);
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn named_map_object_destroyed(&self, name: &str) -> bool {
        self.named_map_object(name).map_or_else(
            || self.map_objects.removed.contains(name),
            |id| !self.entities[id].alive(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{ObjectNames, THIS_OBJECT};

    #[test]
    fn nested_script_restores_each_prior_binding_without_a_tombstone() {
        let mut names = ObjectNames::new();
        let outer = names.enter_script(7);
        let inner = names.enter_script(9);
        assert_eq!(names.get(THIS_OBJECT), Some(&9));
        names.leave_script(inner);
        assert_eq!(names.get(THIS_OBJECT), Some(&7));
        names.leave_script(outer);
        assert_eq!(names.get(THIS_OBJECT), None);
        assert!(!names.removed.contains(THIS_OBJECT));
    }

    #[test]
    fn displaced_names_and_bindings_decode_from_the_original_field_pair() {
        let original = (
            std::collections::BTreeMap::from([("Crew", 7_usize), ("Vehicle", 9)]),
            std::collections::BTreeSet::from(["Former"]),
        );
        let bytes = bincode::serialize(&original).unwrap();
        let mut names: ObjectNames = bincode::deserialize(&bytes).unwrap();
        assert_eq!(bincode::serialize(&names).unwrap(), bytes);
        assert!(!names.valid_for(9));
        names.transfer(7, 9);
        assert_eq!(names.get("Crew"), Some(&9));
        assert_eq!(names.get("Vehicle"), None);
        assert!(names.removed.contains("Vehicle") && names.removed.contains("Former"));
        names.clear();
        assert!(names.valid_for(0) && names.removed.is_empty());
    }
}

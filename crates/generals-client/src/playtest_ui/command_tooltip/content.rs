//! The native popup keeps name, cost and description in distinct child windows.
use bevy::prelude::*;

#[derive(Resource, Default, Clone, PartialEq, Eq)]
pub struct Content {
    pub name: String,
    pub cost: String,
    pub description: String,
    pub hotkey: Option<usize>,
}

impl Content {
    pub(in crate::playtest_ui) fn new(
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            ..default()
        }
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.name.is_empty() && self.description.is_empty() && self.cost.is_empty()
    }

    #[cfg(all(test, local_validation))]
    pub(in crate::playtest_ui) fn joined(&self) -> String {
        if self.cost.is_empty() {
            format!("{}\n{}", self.name, self.description)
        } else {
            format!("{}\n{}\n{}", self.name, self.cost, self.description)
        }
    }

    pub(super) fn title_parts(&self) -> (&str, &str, &str) {
        if let Some(index) = self.hotkey
            && let Some(after) = self.name.get(index..)
            && let Some(letter) = after.chars().next()
        {
            let end = index + letter.len_utf8();
            return (
                &self.name[..index],
                &self.name[index..end],
                &self.name[end..],
            );
        }
        (&self.name, "", "")
    }
}

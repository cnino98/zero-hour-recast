//! FloatUpdateModuleData.cpp: disabled by default; rocking still runs when disabled.
use super::super::{blocks, field, scalar};
use generals_assets::content::Declaration;
use std::error::Error;

pub(in crate::skirmish_data) fn load(object: &Declaration) -> Result<Vec<bool>, Box<dyn Error>> {
    blocks(&object.lines, 0, "Behavior")?
        .into_iter()
        .filter(|module| {
            module[0]
                .tokens
                .get(1)
                .is_some_and(|name| name == "FloatUpdate")
        })
        .map(
            |module| match field(module, 1, "Enabled").map(scalar).transpose()? {
                None => Ok(false),
                Some(value) if value.eq_ignore_ascii_case("yes") => Ok(true),
                Some(value) if value.eq_ignore_ascii_case("no") => Ok(false),
                Some(_) => Err("Invalid FloatUpdate Enabled".into()),
            },
        )
        .collect()
}

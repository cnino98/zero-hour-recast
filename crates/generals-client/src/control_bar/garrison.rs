//! `ControlBarStructureInventory`: source hardcoded inventory/Stop/Evacuate slots.
use super::{Declaration, Error};

// Core ControlBar.cpp CommandSet::m_commandSetFieldParseTable. A command set
// may have more entries than the current WND provides visible command windows.
const MAX_COMMANDS_PER_SET: usize = 18;

pub(super) fn command_slots(
    set: Option<&Declaration>,
    structure_inventory: bool,
) -> Result<Vec<(usize, &str)>, Box<dyn Error>> {
    if structure_inventory {
        let mut commands: Vec<_> = (1..=10)
            .map(|slot| (slot, "Command_StructureExit"))
            .collect();
        commands.extend([(11, "Command_Stop"), (12, "Command_Evacuate")]);
        return Ok(commands);
    }
    let mut commands = Vec::new();
    for line in set.into_iter().flat_map(|set| &set.lines) {
        if line.depth != Some(0) || line.tokens.len() != 2 {
            continue;
        }
        let Ok(slot) = line.tokens[0].parse::<usize>() else {
            continue;
        };
        if !(1..=MAX_COMMANDS_PER_SET).contains(&slot) {
            return Err("command slot outside the original CommandSet capacity".into());
        }
        commands.push((slot, line.tokens[1].as_str()));
    }
    Ok(commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_set_capacity_is_eighteen_independent_of_visible_hud_windows() {
        for (slot, accepted) in [
            (0, false),
            (1, true),
            (14, true),
            (15, true),
            (18, true),
            (19, false),
        ] {
            let file = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
                path: "commandset.ini".into(),
                origin: "test".into(),
                bytes: format!("CommandSet SourceSet\n{slot} = SourceButton\nEnd\n").into_bytes(),
            })
            .unwrap();
            let result = command_slots(Some(&file.declarations[0]), false);
            if accepted {
                assert_eq!(result.unwrap(), [(slot, "SourceButton")]);
            } else {
                assert!(result.is_err());
            }
        }
    }
    #[test]
    fn empty_garrison_uses_native_ten_inventory_slots_and_fixed_stop_evacuate() {
        let commands = command_slots(None, true).unwrap();
        assert_eq!(commands.len(), 12);
        assert!(
            commands[..10]
                .iter()
                .enumerate()
                .all(|(index, &(slot, name))| slot == index + 1 && name == "Command_StructureExit")
        );
        assert_eq!(commands[10], (11, "Command_Stop"));
        assert_eq!(commands[11], (12, "Command_Evacuate"));
        assert!(command_slots(None, false).unwrap().is_empty());
    }
}

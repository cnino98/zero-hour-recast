//! Installed Helix research dependencies. Native ability data uses the common parser.
#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/helix/tests.rs"
    ));
}

pub(in crate::skirmish_data) fn supported(name: &str) -> bool {
    matches!(
        name,
        "Upgrade_ChinaHelixGattlingCannon"
            | "Upgrade_ChinaHelixPropagandaTower"
            | "Upgrade_ChinaHelixBattleBunker"
            | "Upgrade_Infa_ChinaHelixBattleBunker"
            | "Upgrade_HelixNapalmBomb"
            | "Nuke_Upgrade_HelixNukeBomb"
    )
}

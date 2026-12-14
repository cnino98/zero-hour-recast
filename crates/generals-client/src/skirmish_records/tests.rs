use super::*;
use crate::playtest_ui::OpponentSlot;

#[test]
fn native_fresh_difficulty_has_strict_win_thresholds() {
    for (wins, expected) in [
        (0, OpponentSlot::Easy),
        (5, OpponentSlot::Easy),
        (6, OpponentSlot::Medium),
        (10, OpponentSlot::Medium),
        (11, OpponentSlot::Hard),
    ] {
        let records = Records::parse(PathBuf::new(), &format!("Wins = {wins}"));
        assert!(records.initial_difficulty() == expected);
    }
}

#[test]
fn persisted_streaks_and_next_setup_difficulty_preserve_source_and_saved_slots() {
    let root = std::env::temp_dir()
        .join("generals-client-tests")
        .join(format!("skirmish-records-{}", std::process::id()));
    fs::create_dir_all(root.join("UserData")).unwrap();
    fs::create_dir_all(root.join("output")).unwrap();
    let options = root.join("UserData/Options.ini");
    let original = "Wins = 5\nLosses = 2\nWinStreak = 4\nBestWinStreak = 4\nUSACampaign_2 = yes\n";
    fs::write(options.with_file_name("SkirmishStats.ini"), original).unwrap();
    let mut records = Records::load(&options).unwrap();
    assert!(
        crate::skirmish_preferences::Preferences::load(&options, 30)
            .unwrap()
            .slots[1]
            .opponent
            == OpponentSlot::Easy
    );
    records.outcome(true);
    records.write().unwrap();
    let fresh = crate::skirmish_preferences::Preferences::load(&options, 30).unwrap();
    assert!(fresh.slots[1].opponent == OpponentSlot::Medium);
    assert_eq!(fresh.records.number("Wins"), 6);
    assert_eq!(fresh.records.number("WinStreak"), 5);
    assert_eq!(fresh.records.number("BestWinStreak"), 5);
    records.outcome(false);
    records.write().unwrap();
    let loaded = Records::load(&options).unwrap();
    assert_eq!(loaded.number("WinStreak"), 0);
    assert_eq!(loaded.number("BestWinStreak"), 5);
    assert_eq!(loaded.number("Losses"), 3);
    assert_eq!(loaded.text("USACampaign_2"), "yes");
    // Saved SlotList is parsed after the initial honor-based AI default.
    let mut choices = fresh.slots;
    choices[1].opponent = OpponentSlot::Easy;
    let preferences = crate::skirmish_preferences::Preferences::load(&options, 30).unwrap();
    preferences
        .save(
            &choices,
            "maps\\tournament desert\\tournament desert.map",
            42,
            10_000,
            false,
            30,
        )
        .unwrap();
    assert!(
        crate::skirmish_preferences::Preferences::load(&options, 30)
            .unwrap()
            .slots[1]
            .opponent
            == OpponentSlot::Easy
    );
    assert_eq!(
        fs::read_to_string(options.with_file_name("SkirmishStats.ini")).unwrap(),
        original
    );
    assert!(!root.join("output/SkirmishStats.ini.tmp").exists());
    fs::remove_dir_all(root).unwrap();
}

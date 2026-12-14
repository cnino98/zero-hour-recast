//! SH `SkirmishBattleHonors` and score-screen local skirmish report persistence.
use generals_sim::skirmish::{OpponentDifficulty, Skirmish};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};
mod honors;
mod presentation;
#[cfg(test)]
mod tests;

pub struct Records {
    path: PathBuf,
    fields: BTreeMap<String, String>,
}

impl Records {
    pub fn load(options: &Path) -> Result<Self, Box<dyn Error>> {
        let root = options
            .parent()
            .and_then(Path::parent)
            .ok_or("options have no game root")?;
        let path = root.join("output/SkirmishStats.ini");
        let source = match read(&path)? {
            Some(source) => source,
            None => read(&options.with_file_name("SkirmishStats.ini"))?.unwrap_or_default(),
        };
        Ok(Self::parse(path, &source))
    }

    pub(super) fn parse(path: PathBuf, source: &str) -> Self {
        Self {
            path,
            fields: source
                .lines()
                .filter_map(|line| {
                    let (key, value) = line.split_once('=')?;
                    Some((key.trim().to_owned(), value.trim().to_owned()))
                })
                .collect(),
        }
    }

    pub fn number(&self, field: &str) -> u32 {
        self.fields
            .get(field)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    }

    pub fn text(&self, field: &str) -> &str {
        self.fields.get(field).map_or("", String::as_str)
    }

    fn set(&mut self, field: &str, value: u32) {
        self.fields.insert(field.to_owned(), value.to_string());
    }

    pub fn initial_difficulty(&self) -> crate::playtest_ui::OpponentSlot {
        use crate::playtest_ui::OpponentSlot;
        match self.number("Wins") {
            11.. => OpponentSlot::Hard,
            6..=10 => OpponentSlot::Medium,
            _ => OpponentSlot::Easy,
        }
    }

    /// `ScoreScreen::populatePlayerInfo` counts a defeated observer who quits,
    /// but excludes an active sandbox or a match still awaiting global outcome.
    pub fn report(&mut self, game: &Skirmish, map: &str) -> Result<bool, Box<dyn Error>> {
        if game.slots[0].difficulty.is_some() || (game.ended_at.is_none() && !game.defeated[0]) {
            return Ok(false);
        }
        let won = game.outcome.is_some_and(|winner| game.allied(0, winner));
        self.outcome(won);
        if won {
            self.honors(game, map);
        }
        // Native loyalty honors above use the PREVIOUS loyalty count and side.
        let side = game.players[0].side.as_deref().unwrap_or("");
        let loyal = if self.text("LastHouse") == side {
            self.number("LoyalGames").wrapping_add(1)
        } else {
            0
        };
        self.fields.insert("LastHouse".into(), side.to_owned());
        self.set("LoyalGames", loyal);
        self.write()?;
        Ok(true)
    }

    fn outcome(&mut self, won: bool) {
        let counter = if won { "Wins" } else { "Losses" };
        self.set(counter, self.number(counter).wrapping_add(1));
        let streak = if won {
            self.number("WinStreak").wrapping_add(1)
        } else {
            0
        };
        self.set("WinStreak", streak);
        if won {
            self.set("BestWinStreak", self.number("BestWinStreak").max(streak));
        }
    }

    fn write(&self) -> Result<(), Box<dyn Error>> {
        let mut text = String::new();
        for (key, value) in &self.fields {
            writeln!(text, "{key} = {value}")?;
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self.path.with_extension("ini.tmp");
        fs::write(&temporary, text)?;
        fs::rename(temporary, &self.path)?;
        Ok(())
    }
}

fn read(path: &Path) -> Result<Option<String>, io::Error> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            eprintln!(
                "Ignoring invalid skirmish records {}: {error}",
                path.display()
            );
            Ok(Some(String::new()))
        }
        Err(error) => Err(error),
    }
}

impl Records {
    pub fn map_success(&self, map: &str, capacity: usize) -> usize {
        let map = map.replace('/', "\\");
        let hard = self.number(&format!("{map}_4"));
        if hard == u32::try_from(capacity.saturating_sub(1)).expect("source map capacity")
            && hard > 0
        {
            4
        } else if hard > 0 {
            3
        } else if self.number(&format!("{map}_3")) > 0 {
            2
        } else {
            usize::from(self.number(&format!("{map}_2")) > 0)
        }
    }
}

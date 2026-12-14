//! Source window order, list columns and modal ownership for saved games and replays.
use super::results::{self, Window};
use generals_assets::virtual_assets::VirtualAssets;
use std::{collections::BTreeMap, error::Error};

pub struct Item {
    pub name: String,
    pub kind: String,
    pub label: Option<String>,
    pub dialog: Option<String>,
    pub window: Window,
    pub columns: Vec<f32>,
    pub entry: Option<super::name_entry::Style>,
}

pub struct Data(pub BTreeMap<String, Vec<Item>>);

impl Data {
    pub fn images(&self) -> impl Iterator<Item = &str> {
        self.0
            .values()
            .flatten()
            .filter_map(|item| item.window.image.as_deref())
    }

    pub fn load(
        assets: &VirtualAssets,
        labels: &BTreeMap<String, String>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut files = BTreeMap::new();
        for file in [
            "SaveLoad",
            "PopupSaveLoad",
            "PopupReplay",
            "ReplayMenu",
            "CreditsMenu",
            "MessageBox",
            "QuitMessageBox",
        ] {
            let asset = assets.read(&format!("window/menus/{}.wnd", file.to_ascii_lowercase()))?;
            let source = std::str::from_utf8(&asset.bytes)?;
            let mut items = Vec::new();
            let mut dialog = None;
            for block in source.split("WINDOWTYPE = ").skip(1) {
                let name = results::quoted(results::property(block, "NAME")?)?;
                let (_, short) = name.split_once(':').ok_or("WND name without namespace")?;
                // gogoMessageBox replaces its label placeholders at runtime.
                // Only the three color-drawn backing windows are loaded here.
                let message_frame = matches!(file, "MessageBox" | "QuitMessageBox");
                if message_frame
                    && !(block.starts_with("USER;") && matches!(short, "" | "MessageBoxParent"))
                {
                    continue;
                }
                // The full-screen and popup layouts declare each modal subtree
                // consecutively following the file list.
                if short.ends_with("ConfirmParent")
                    || matches!(short, "SaveDescParent" | "PopupReplaySaved")
                {
                    dialog = Some(short.to_owned());
                } else if short.eq_ignore_ascii_case("line") {
                    dialog = None;
                }
                let mut columns: Vec<f32> = block
                    .split("COLUMNSWIDTH:")
                    .skip(1)
                    .map(|part| part.split([',', ';']).next().unwrap_or("").trim().parse())
                    .collect::<Result<_, _>>()?;
                // ReplayMenuInit widens the combined date/time column in the stock four-column WND.
                if file == "ReplayMenu" && columns.len() == 4 && columns[1] < columns[2] {
                    columns.swap(1, 2);
                }
                let label = block
                    .lines()
                    .map(str::trim)
                    .find(|line| line.starts_with("TEXT = "))
                    .and_then(|line| line.split('"').nth(1))
                    .filter(|s| s.contains(':'))
                    .map(str::to_owned);
                let mut window = results::window(block, labels)?;
                if block.starts_with("USER;")
                    && !results::property(block, "STATUS")?
                        .split('+')
                        .any(|flag| flag == "IMAGE")
                {
                    window.image = None;
                }
                let entry = (matches!(short, "EntryDesc" | "TextEntryReplayName"))
                    .then(|| super::name_entry::Style::read(block))
                    .transpose()?;
                items.push(Item {
                    entry,
                    name: name.into(),
                    kind: block.split(';').next().unwrap_or("").trim().to_owned(),
                    dialog: dialog.clone(),
                    label,
                    window,
                    columns,
                });
            }
            files.insert(file.to_owned(), items);
        }
        Ok(Self(files))
    }
}

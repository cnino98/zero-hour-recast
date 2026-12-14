use super::Mode;
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) struct Entry {
    pub(super) path: Option<PathBuf>,
    pub(super) name: String,
    pub(super) time: String,
    pub(super) date: String,
    pub(super) map: String,
    pub(super) map_title: String,
    pub(super) missing_map: bool,
    pub(super) version: String,
    pub(super) compatible: bool,
    pub(super) tooltip: String,
}
pub(super) fn read(folder: &Path, mode: Mode) -> Result<Vec<Entry>, String> {
    let extension = if matches!(mode, Mode::Replays | Mode::SaveReplay) {
        "rep"
    } else {
        "sav"
    };
    let mut rows = Vec::new();
    let entries = match fs::read_dir(folder) {
        Ok(entries) => Some(entries),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    for entry in entries.into_iter().flatten() {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if !entry.file_type().map_err(|e| e.to_string())?.is_file()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            continue;
        }
        // Native browsers skip files without a readable header.
        if let Ok(info) =
            crate::persistence::file_info(&path, matches!(mode, Mode::Replays | Mode::SaveReplay))
        {
            rows.push((info, path));
        }
    }
    if matches!(mode, Mode::Replays | Mode::SaveReplay) {
        rows.sort_by(|a, b| a.1.cmp(&b.1));
    } else {
        rows.sort_by(|a, b| {
            b.0.created_unix_seconds
                .cmp(&a.0.created_unix_seconds)
                .then_with(|| a.1.cmp(&b.1))
        });
    }
    let mut entries = Vec::new();
    if mode == Mode::SaveLoad {
        entries.push(Entry {
            path: None,
            name: String::new(),
            time: String::new(),
            date: String::new(),
            map: String::new(),
            map_title: String::new(),
            missing_map: false,
            version: String::new(),
            compatible: true,
            tooltip: String::new(),
        });
    }
    let executable = if rows.is_empty() {
        None
    } else {
        Some(crate::persistence::executable_identity()?)
    };
    let stamps = super::date_time::format(
        &rows
            .iter()
            .map(|(info, _)| info.created_unix_seconds)
            .collect::<Vec<_>>(),
    )?;
    for ((info, path), stamp) in rows.into_iter().zip(stamps) {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let seconds = info.elapsed_seconds;
        let tooltip = format!(
            "{:02}:{:02}:{:02} ({} fps)",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60,
            info.frame.checked_div(seconds).unwrap_or(0)
        );
        entries.push(Entry {
            path: Some(path),
            name: if matches!(mode, Mode::Replays | Mode::SaveReplay) {
                name
            } else {
                info.description.unwrap_or(name)
            },
            date: stamp.date,
            time: stamp.time,
            map: info.map,
            map_title: String::new(),
            missing_map: false,
            version: info.version,
            compatible: info.format_compatible && executable == Some(info.identity.executable),
            tooltip,
        });
    }
    Ok(entries)
}

/// `GameState::findNextSaveFilename` uses the lowest unused eight-digit number.
pub(super) fn destination(directory: &Path) -> Result<PathBuf, String> {
    for index in 0..=99_999_999 {
        let path = directory.join(format!("{index:08}.sav"));
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(path),
            Ok(_) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("No free saved-game filename".into())
}

pub(super) fn copy_to_desktop(source: &Path) -> Result<(), String> {
    let desktop = std::env::home_dir()
        .ok_or("User desktop is unavailable")?
        .join("Desktop");
    copy(
        source,
        &desktop.join(source.file_name().ok_or("Replay has no filename")?),
    )
}

fn copy(source: &Path, destination: &Path) -> Result<(), String> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    // ReplayMenu copies the selected replay with its original filename after confirmation.
    let mut input = File::open(source).map_err(|e| e.to_string())?;
    let temp = destination.with_extension(format!(
        "rep.{}.{}.tmp",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    let result = io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    let result = result.and_then(|()| fs::rename(&temp, destination));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|e| e.to_string())
}

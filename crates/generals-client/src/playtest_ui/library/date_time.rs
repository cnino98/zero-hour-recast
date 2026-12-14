//! `GameState` browsers use the user's short date and time without seconds.
use chrono::{DateTime, Utc};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub(super) struct Stamp {
    pub date: String,
    pub time: String,
}

pub(super) fn format(timestamps: &[u64]) -> Result<Vec<Stamp>, String> {
    if timestamps.is_empty() {
        return Ok(Vec::new());
    }
    let seconds = timestamps
        .iter()
        .map(|&value| {
            let seconds = i64::try_from(value).map_err(|error| error.to_string())?;
            DateTime::<Utc>::from_timestamp(seconds, 0)
                .ok_or_else(|| "Invalid file timestamp".to_owned())?;
            Ok(seconds)
        })
        .collect::<Result<Vec<_>, String>>()?;
    #[cfg(target_os = "macos")]
    {
        macos::format(&seconds)
    }
    #[cfg(target_os = "windows")]
    {
        windows::format(&seconds)
    }
    #[cfg(target_os = "linux")]
    {
        linux::format(&seconds)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    Err("User regional date formatting is unavailable on this platform".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn empty_browser_needs_no_regional_backend_and_invalid_dates_are_rejected() {
        assert!(super::format(&[]).unwrap().is_empty());
        assert!(super::format(&[u64::MAX]).is_err());
    }
}

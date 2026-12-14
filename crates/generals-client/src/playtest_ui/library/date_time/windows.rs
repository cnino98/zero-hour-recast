use super::Stamp;
use ::windows::{Foundation::DateTime, Globalization::DateTimeFormatting::DateTimeFormatter};

pub(super) fn format(seconds: &[i64]) -> Result<Vec<Stamp>, String> {
    let date = DateTimeFormatter::ShortDate().map_err(|error| error.to_string())?;
    let time = DateTimeFormatter::ShortTime().map_err(|error| error.to_string())?;
    seconds
        .iter()
        .map(|&seconds| {
            // WinRT DateTime stores UTC 100ns ticks from the Windows 1601 epoch.
            const UNIX_EPOCH_SECONDS: i64 = 11_644_473_600;
            const TICKS_PER_SECOND: i64 = 10_000_000;
            let ticks = seconds
                .checked_add(UNIX_EPOCH_SECONDS)
                .and_then(|value| value.checked_mul(TICKS_PER_SECOND))
                .ok_or_else(|| "File timestamp exceeds the Windows DateTime range".to_owned())?;
            let instant = DateTime {
                UniversalTime: ticks,
            };
            Ok(Stamp {
                date: date
                    .Format(instant)
                    .map_err(|error| error.to_string())?
                    .to_string(),
                time: time
                    .Format(instant)
                    .map_err(|error| error.to_string())?
                    .to_string(),
            })
        })
        .collect()
}

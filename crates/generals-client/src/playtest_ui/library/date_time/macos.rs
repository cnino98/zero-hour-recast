use super::Stamp;
use num_traits::ToPrimitive;
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle};

pub(super) fn format(seconds: &[i64]) -> Result<Vec<Stamp>, String> {
    // A fresh formatter snapshot picks up current user regional overrides on
    // every list opening, without mutating process locale or system settings.
    let date = NSDateFormatter::new();
    date.setDateStyle(NSDateFormatterStyle::ShortStyle);
    date.setTimeStyle(NSDateFormatterStyle::NoStyle);
    let time = NSDateFormatter::new();
    time.setDateStyle(NSDateFormatterStyle::NoStyle);
    time.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    using(seconds, &date, &time)
}

fn using(
    seconds: &[i64],
    date: &NSDateFormatter,
    time: &NSDateFormatter,
) -> Result<Vec<Stamp>, String> {
    seconds
        .iter()
        .map(|value| {
            let instant = NSDate::dateWithTimeIntervalSince1970(
                value
                    .to_f64()
                    .ok_or_else(|| "File timestamp cannot be represented by NSDate".to_owned())?,
            );
            Ok(Stamp {
                date: date.stringFromDate(&instant).to_string(),
                time: time.stringFromDate(&instant).to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSLocale, NSString, NSTimeZone};

    fn snapshot(locale: &str, date_pattern: Option<&str>, time_pattern: Option<&str>) -> Stamp {
        let date = NSDateFormatter::new();
        let time = NSDateFormatter::new();
        let locale = NSLocale::localeWithLocaleIdentifier(&NSString::from_str(locale));
        let zone = NSTimeZone::timeZoneForSecondsFromGMT(0);
        for formatter in [&*date, &*time] {
            formatter.setLocale(Some(&locale));
            formatter.setTimeZone(Some(&zone));
        }
        date.setDateStyle(NSDateFormatterStyle::ShortStyle);
        date.setTimeStyle(NSDateFormatterStyle::NoStyle);
        time.setDateStyle(NSDateFormatterStyle::NoStyle);
        time.setTimeStyle(NSDateFormatterStyle::ShortStyle);
        if let Some(pattern) = date_pattern {
            date.setDateFormat(Some(&NSString::from_str(pattern)));
        }
        if let Some(pattern) = time_pattern {
            time.setDateFormat(Some(&NSString::from_str(pattern)));
        }
        let instant = chrono::DateTime::parse_from_rfc3339("2026-12-04T15:04:59Z").unwrap();
        using(&[instant.timestamp()], &date, &time)
            .unwrap()
            .remove(0)
    }

    #[test]
    fn native_short_styles_follow_twelve_and_twenty_four_hour_regions_without_seconds() {
        let us = snapshot("en_US", None, None);
        let fr = snapshot("fr_FR", None, None);
        assert_eq!(
            us.time
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>(),
            "3:04PM"
        );
        assert_eq!(fr.time, "15:04");
        assert_ne!(us.date, fr.date);
        assert!(!us.time.contains("59") && !fr.time.contains("59"));
    }

    #[test]
    fn formatter_instances_preserve_custom_regional_order_and_non_ascii_literals() {
        let custom = snapshot("ja_JP", Some("yyyy年MM月dd日"), Some("HH時mm分"));
        assert_eq!(custom.date, "2026年12月04日");
        assert_eq!(custom.time, "15時04分");
        // The explicit custom formatter did not alter another regional snapshot.
        assert_eq!(snapshot("fr_FR", None, None).time, "15:04");
    }
}

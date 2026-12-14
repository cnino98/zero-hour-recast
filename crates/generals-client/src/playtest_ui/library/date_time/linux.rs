use super::Stamp;
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(super) fn format(seconds: &[i64]) -> Result<Vec<Stamp>, String> {
    let locale = Command::new("locale")
        .args(["-k", "LC_TIME"])
        .output()
        .map_err(|error| format!("Unable to read user LC_TIME: {error}"))?;
    if !locale.status.success() {
        return Err(format!(
            "Unable to read user LC_TIME: {}",
            String::from_utf8_lossy(&locale.stderr)
        ));
    }
    let locale = String::from_utf8(locale.stdout).map_err(|error| error.to_string())?;
    let pattern = short_time(&locale)?;
    // One GNU date process formats the whole opened list in the current locale
    // and time zone. Record separators preserve non-ASCII and wrapped literals.
    let format = format!("+%x\u{1f}{pattern}\u{1e}");
    let mut child = Command::new("date")
        .args(["--file=-", &format])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Unable to start regional date formatter: {error}"))?;
    let mut input = child
        .stdin
        .take()
        .ok_or("Regional date formatter has no input pipe")?;
    let mut values = Vec::new();
    for value in seconds {
        writeln!(values, "@{value}").expect("writing to a byte vector cannot fail");
    }
    // Drain output while feeding input, even for a large save/replay directory.
    let writer = std::thread::spawn(move || input.write_all(&values));
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    writer
        .join()
        .map_err(|_| "Regional date input writer failed")?
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Regional date formatter failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let output = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    let mut records = output.split('\u{1e}');
    let mut result = Vec::with_capacity(seconds.len());
    for index in 0..seconds.len() {
        let record = records
            .next()
            .ok_or("Regional date formatter omitted a file")?;
        let record = if index == 0 {
            record
        } else {
            record
                .strip_prefix('\n')
                .ok_or("Regional date separator is invalid")?
        };
        let (date, time) = record
            .split_once('\u{1f}')
            .ok_or("Regional date fields are invalid")?;
        result.push(Stamp {
            date: date.into(),
            time: time.into(),
        });
    }
    if records.next() != Some("\n") || records.next().is_some() {
        return Err("Regional date formatter returned an unexpected file count".into());
    }
    Ok(result)
}

fn field<'a>(locale: &'a str, name: &str) -> Result<&'a str, String> {
    locale
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key == name)
                .then(|| {
                    value
                        .strip_prefix('"')
                        .and_then(|value| value.strip_suffix('"'))
                })
                .flatten()
        })
        .ok_or_else(|| format!("LC_TIME lacks {name}"))
}

type Token = (String, Option<char>);
fn tokens(pattern: &str) -> Result<Vec<Token>, String> {
    let mut chars = pattern.chars().peekable();
    let mut result: Vec<Token> = Vec::new();
    while let Some(value) = chars.next() {
        if value != '%' {
            if let Some((literal, None)) = result.last_mut() {
                literal.push(value);
            } else {
                result.push((value.to_string(), None));
            }
            continue;
        }
        let mut text = String::from('%');
        while chars
            .peek()
            .is_some_and(|value| "-_0^#EO123456789:".contains(*value))
        {
            text.push(chars.next().expect("peeked modifier"));
        }
        let code = chars
            .next()
            .ok_or("LC_TIME contains an incomplete format directive")?;
        text.push(code);
        result.push((text, Some(code)));
    }
    Ok(result)
}

fn short_time(locale: &str) -> Result<String, String> {
    let base = field(locale, "t_fmt")?;
    let mut parts = tokens(base)?;
    for _ in 0..4 {
        let mut expanded = Vec::new();
        let mut changed = false;
        for part in parts {
            let replacement = match part.1 {
                Some('T') => Some("%H:%M:%S"),
                Some('R') => Some("%H:%M"),
                Some('r') => Some(field(locale, "t_fmt_ampm")?),
                Some('X') => Some(base),
                _ => None,
            };
            if let Some(value) = replacement {
                expanded.extend(tokens(value)?);
                changed = true;
            } else {
                expanded.push(part);
            }
        }
        parts = expanded;
        if !changed {
            break;
        }
    }
    if parts
        .iter()
        .any(|part| matches!(part.1, Some('T' | 'R' | 'r' | 'X')))
    {
        return Err("LC_TIME contains recursive time format aliases".into());
    }
    for index in 0..parts.len() {
        if !matches!(parts[index].1, Some('S' | 'N')) {
            continue;
        }
        if index > 0 && parts[index - 1].1.is_none() {
            if parts[index - 1]
                .0
                .chars()
                .all(|value| !value.is_alphanumeric())
            {
                parts[index - 1].0.clear();
            } else if let Some((suffix, None)) = parts.get_mut(index + 1) {
                *suffix = suffix.trim_start_matches(char::is_alphabetic).to_owned();
            }
        } else if let Some((separator, None)) = parts.get_mut(index + 1) {
            *separator = separator
                .trim_start_matches(|value: char| !value.is_alphanumeric())
                .to_owned();
        }
        parts[index].0.clear();
    }
    Ok(parts.into_iter().map(|part| part.0).collect())
}

#[cfg(test)]
mod tests {
    use super::short_time;

    #[test]
    fn native_time_patterns_keep_clock_choice_custom_separators_and_unicode_units() {
        for (pattern, expected) in [
            ("%H:%M:%S", "%H:%M"),
            ("%r", "%I:%M %p"),
            ("%T", "%H:%M"),
            ("%H.%M.%OS Uhr", "%H.%M Uhr"),
            ("%H時%M分%S秒", "%H時%M分"),
            ("%%S %H:%M", "%%S %H:%M"),
        ] {
            let locale = format!("t_fmt=\"{pattern}\"\nt_fmt_ampm=\"%I:%M:%S %p\"\n");
            assert_eq!(short_time(&locale).unwrap(), expected);
        }
    }

    #[test]
    fn native_batch_preserves_file_order_and_omits_seconds() {
        let values = super::format(&[0, 1]).unwrap();
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].date, values[1].date);
        assert_eq!(values[0].time, values[1].time);
    }
}

//! Ordered INI blocks, scalar lookup and shared typed field readers.
use generals_assets::content::ContentLine;
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND;
use std::error::Error;

pub fn blocks<'a>(
    lines: &'a [ContentLine],
    depth: u32,
    key: &str,
) -> Result<Vec<&'a [ContentLine]>, Box<dyn Error>> {
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.depth == Some(depth) && line.tokens.first().is_some_and(|token| token == key) {
            let end = lines[index + 1..]
                .iter()
                .position(|line| {
                    line.depth == Some(depth)
                        && line
                            .tokens
                            .first()
                            .is_some_and(|token| token.eq_ignore_ascii_case("End"))
                })
                .ok_or_else(|| format!("unclosed {key} block at line {}", line.line))?;
            found.push(&lines[index..=index + 1 + end]);
        }
    }
    Ok(found)
}

pub fn field<'a>(lines: &'a [ContentLine], depth: u32, key: &str) -> Option<&'a ContentLine> {
    // INI::initFromINI dispatches fields sequentially; scalar parsers overwrite prior values.
    lines.iter().rev().find(|line| {
        line.depth == Some(depth) && line.tokens.first().is_some_and(|token| token == key)
    })
}

pub fn scalar(line: &ContentLine) -> Result<&str, Box<dyn Error>> {
    let [_, value] = line.tokens.as_slice() else {
        return Err(format!("expected scalar at line {}: {:?}", line.line, line.tokens).into());
    };
    Ok(value)
}

pub fn text<'a>(
    lines: &'a [ContentLine],
    depth: u32,
    key: &str,
) -> Result<&'a str, Box<dyn Error>> {
    scalar(field(lines, depth, key).ok_or_else(|| format!("missing {key}"))?)
}

pub fn unsigned(lines: &[ContentLine], depth: u32, key: &str) -> Result<u32, Box<dyn Error>> {
    Ok(text(lines, depth, key)?.parse()?)
}

pub fn finite_number(text: &str) -> Result<f32, Box<dyn Error>> {
    let value = source_real(text)?;
    if value < 0.0 {
        return Err(format!("invalid nonnegative source number {text}").into());
    }
    Ok(value)
}

pub fn source_real(text: &str) -> Result<f32, Box<dyn Error>> {
    // Pinned C++20 INI::scanReal/scanType ignores from_chars' trailing-text pointer.
    let token = text.strip_prefix('+').unwrap_or(text);
    let bytes = token.as_bytes();
    let mut end = usize::from(bytes.first() == Some(&b'-'));
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    let mantissa_end = end;
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let digits_start = exponent_end;
        while bytes.get(exponent_end).is_some_and(u8::is_ascii_digit) {
            exponent_end += 1;
        }
        // from_chars leaves an incomplete exponent outside the consumed prefix.
        if exponent_end > digits_start {
            end = exponent_end;
        }
    }
    let value: f32 = token[..end].parse()?;
    let underflow = value == 0.0
        && bytes[..mantissa_end]
            .iter()
            .any(|byte| matches!(byte, b'1'..=b'9'));
    if !value.is_finite() || underflow {
        return Err(format!("invalid finite source number {text}").into());
    }
    Ok(value)
}

pub fn number(lines: &[ContentLine], depth: u32, key: &str) -> Result<f32, Box<dyn Error>> {
    finite_number(text(lines, depth, key)?)
}

pub fn optional_number(
    lines: &[ContentLine],
    key: &str,
    default: f32,
) -> Result<f32, Box<dyn Error>> {
    field(lines, 0, key).map_or(Ok(default), |line| finite_number(scalar(line)?))
}

pub fn duration_frames(line: &ContentLine) -> Result<u32, Box<dyn Error>> {
    // All active AI millisecond fields are integer-valued in the installed INIs.
    let milliseconds: u32 = scalar(line)?.parse()?;
    Ok(u32::try_from(
        (u64::from(milliseconds) * u64::from(LOGIC_FRAMES_PER_SECOND)).div_ceil(1000),
    )?)
}

// Behavior fields are one level below the module header. Keep absent
// defaults distinct from malformed values and from signed Real fields.
pub(super) fn module_number(
    lines: &[ContentLine],
    key: &str,
    default: f32,
) -> Result<f32, Box<dyn Error>> {
    field(lines, 1, key).map_or(Ok(default), |line| finite_number(scalar(line)?))
}

pub(super) fn module_frames(lines: &[ContentLine], key: &str) -> Result<u32, Box<dyn Error>> {
    field(lines, 1, key).map_or(Ok(0), duration_frames)
}

pub(super) fn module_name(
    lines: &[ContentLine],
    key: &str,
    default: &str,
) -> Result<String, Box<dyn Error>> {
    Ok(field(lines, 1, key)
        .map(scalar)
        .transpose()?
        .unwrap_or(default)
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn module_reads_preserve_depth_last_assignment_and_invalid_values() {
        let file = content::scan(Asset {
            path: "object.ini".into(),
            origin: "fixture".into(),
            bytes: b"Object Prop\nBehavior = LifetimeUpdate Tag\nMinLifetime = 50\nMinLifetime = 101\nMaxLifetime = broken\nEnd\nMinLifetime = 500\nEnd\n".to_vec(),
        }).unwrap();
        let lines = &file.declarations[0].lines;
        assert_eq!(module_frames(lines, "MinLifetime").unwrap(), 4);
        assert!(module_frames(lines, "MaxLifetime").is_err());
        assert_eq!(module_frames(lines, "InitialDelay").unwrap(), 0);
        assert_eq!(
            module_number(lines, "MissingHeight", -1.0)
                .unwrap()
                .to_bits(),
            (-1.0_f32).to_bits()
        );
        assert!(module_number(lines, "MaxLifetime", 0.0).is_err());
    }
}

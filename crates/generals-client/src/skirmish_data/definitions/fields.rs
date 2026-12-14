//! Ordered INI blocks, scalar lookup and shared typed field readers.
use generals_assets::content::{ContentFile, ContentLine, Declaration};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND;
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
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
pub(in crate::skirmish_data) fn module_number(
    lines: &[ContentLine],
    key: &str,
    default: f32,
) -> Result<f32, Box<dyn Error>> {
    field(lines, 1, key).map_or(Ok(default), |line| finite_number(scalar(line)?))
}

pub(in crate::skirmish_data) fn module_frames(
    lines: &[ContentLine],
    key: &str,
) -> Result<u32, Box<dyn Error>> {
    field(lines, 1, key).map_or(Ok(0), duration_frames)
}

pub(in crate::skirmish_data) fn module_name(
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

pub fn fx_definition<'a>(
    files: &'a [ContentFile],
    name: &str,
) -> Result<Option<&'a Declaration>, Box<dyn Error>> {
    if name.eq_ignore_ascii_case("NONE") {
        return Ok(None);
    }
    let mut found = None;
    for file in files {
        for declaration in &file.declarations {
            if declaration.kind != "FXList" || declaration.name != name {
                continue;
            }
            if declaration.parent.is_some()
                || declaration.lines.iter().any(|line| line.depth.is_none())
            {
                return Err(format!("unresolved FXList {name} in {}", file.path).into());
            }
            found = Some(declaration);
        }
    }
    Ok(found)
}

pub fn definition<'a>(
    files: &'a [ContentFile],
    kind: &str,
    name: &str,
) -> Result<&'a Declaration, Box<dyn Error>> {
    let mut found = None;
    for file in files {
        for declaration in &file.declarations {
            if declaration.kind == kind && declaration.name == name {
                // ObjectCreationListStore::parseObjectCreationListDefinition
                // clears the existing list before reading its new nuggets.
                if (found.is_some() && kind != "ObjectCreationList")
                    || declaration.parent.is_some()
                    || declaration.lines.iter().any(|line| line.depth.is_none())
                {
                    return Err(
                        format!("ambiguous or unresolved {kind} {name} in {}", file.path).into(),
                    );
                }
                found = Some(declaration);
            }
        }
    }
    found.ok_or_else(|| format!("missing {kind} {name}").into())
}

pub fn has_flag(lines: &[ContentLine], key: &str, flag: &str) -> bool {
    field(lines, 0, key).is_some_and(|line| line.tokens.iter().skip(1).any(|value| value == flag))
}

pub(in crate::skirmish_data) fn normal_set<'a>(
    lines: &'a [ContentLine],
    key: &str,
) -> Result<Option<&'a [ContentLine]>, Box<dyn Error>> {
    let mut found = None;
    for block in blocks(lines, 0, key)? {
        // ArmorTemplateSet/WeaponTemplateSet::clear start with no condition bits.
        if field(block, 1, "Conditions").is_none_or(|conditions| {
            conditions.tokens[1..]
                .iter()
                .all(|value| value.eq_ignore_ascii_case("NONE"))
        }) {
            if found.is_some() {
                return Err(format!("multiple normal {key} blocks").into());
            }
            found = Some(block);
        }
    }
    Ok(found)
}

pub(in crate::skirmish_data) fn selected_pair<'a>(
    lines: &'a [ContentLine],
    depth: u32,
    key: &str,
    selection: &str,
) -> Result<Option<&'a str>, Box<dyn Error>> {
    let mut found = None;
    for line in lines {
        if line.depth == Some(depth)
            && line.tokens.first().is_some_and(|token| token == key)
            && line.tokens.get(1).is_some_and(|token| token == selection)
        {
            if found.is_some() || line.tokens.len() != 3 {
                return Err(format!("ambiguous {key} {selection}").into());
            }
            found = Some(line.tokens[2].as_str());
        }
    }
    Ok(found)
}

pub(in crate::skirmish_data) fn duration(
    lines: &[ContentLine],
    depth: u32,
    key: &str,
) -> Result<f32, Box<dyn Error>> {
    // INI::parseDurationUnsignedInt and WeaponTemplate::parseShotDelay round up to logic frames.
    Ok(
        (number(lines, depth, key)? * LOGIC_FRAMES_PER_SECOND_REAL / 1000.0).ceil()
            / LOGIC_FRAMES_PER_SECOND_REAL,
    )
}

pub(in crate::skirmish_data) fn optional_text<'a>(
    lines: &'a [ContentLine],
    key: &str,
) -> Result<&'a str, Box<dyn Error>> {
    field(lines, 0, key).map_or(Ok(""), scalar)
}

pub(in crate::skirmish_data) fn placement_angle(
    lines: &[ContentLine],
) -> Result<f32, Box<dyn Error>> {
    let Some(line) = field(lines, 0, "PlacementViewAngle") else {
        return Ok(0.0);
    };
    let angle: f32 = scalar(line)?.parse()?;
    if !angle.is_finite() {
        return Err("non-finite PlacementViewAngle".into());
    }
    Ok(angle.to_radians())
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

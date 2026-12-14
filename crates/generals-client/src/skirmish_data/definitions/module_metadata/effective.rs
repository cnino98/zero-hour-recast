use super::{ModuleInfo, TemplateMetadata};
use generals_assets::content::{ContentFile, ContentLine};
use std::collections::BTreeMap;

fn copy(line: &ContentLine, depth: u32) -> ContentLine {
    ContentLine {
        line: line.line,
        tokens: line.tokens.clone(),
        raw: line.raw.clone(),
        assigned: line.assigned,
        depth: Some(depth),
    }
}

fn append_module_lines(
    output: &mut Vec<ContentLine>,
    entry: &ModuleInfo,
    baseline: &[ContentFile],
    overrides: &[ContentFile],
) -> Result<(), String> {
    let file = baseline
        .iter()
        .chain(overrides)
        .find(|file| file.path == entry.source.path && file.origin == entry.source.origin)
        .ok_or("effective module source file missing")?;
    // Source headers stay in lexical order. An earlier Upgrade can contain
    // fields merged from another file with the very same line number. Locate
    // the owning object first, then search its original, unflattened lines.
    let after = file
        .declarations
        .partition_point(|decl| decl.line < entry.source.line);
    let object = file.declarations[..after]
        .last()
        .filter(|decl| matches!(decl.kind.as_str(), "Object" | "ObjectReskin"))
        .ok_or("effective module source object missing")?;
    let start = object
        .lines
        .binary_search_by_key(&entry.source.line, |line| line.line)
        .map_err(|_| "effective module source body missing")?;
    let lines = &object.lines[start..];
    let depth = lines[0]
        .depth
        .ok_or("effective module source depth missing")?;
    let end = super::end_of_block(lines, 0, depth)?;
    for line in &lines[..=end] {
        let relative = line
            .depth
            .ok_or("effective module source depth missing")?
            .checked_sub(depth)
            .ok_or("effective module body crosses source block")?;
        output.push(copy(line, relative));
    }
    Ok(())
}

pub fn reconcile(
    files: &mut [ContentFile],
    baseline: &[ContentFile],
    overrides: &[ContentFile],
    metadata: &BTreeMap<String, TemplateMetadata>,
) -> Result<(), String> {
    for file in files {
        for declaration in &mut file.declarations {
            if declaration.kind != "Object" {
                continue;
            }
            let Some(value) = metadata.get(&declaration.name) else {
                continue;
            };
            let mut lines = Vec::new();
            let mut index = 0;
            // Only the last End closes the object. Retained WeaponSet,
            // ArmorSet and other non-module blocks also end at depth zero.
            while index + 1 < declaration.lines.len() {
                let line = &declaration.lines[index];
                if line.depth == Some(0) {
                    let key = line.tokens.first().ok_or("empty effective object line")?;
                    if matches!(
                        key.as_str(),
                        "Body"
                            | "Behavior"
                            | "Draw"
                            | "ClientUpdate"
                            | "InheritableModule"
                            | "OverrideableByLikeKind"
                    ) {
                        index = super::end_of_block(&declaration.lines, index, 0)? + 1;
                        continue;
                    }
                    if matches!(key.as_str(), "KindOf" | "IsTrainable") {
                        index += 1;
                        continue;
                    }
                }
                lines.push(copy(
                    line,
                    line.depth.ok_or("effective object depth missing")?,
                ));
                index += 1;
            }
            for entries in &value.modules {
                for entry in entries {
                    append_module_lines(&mut lines, entry, baseline, overrides)?;
                }
            }
            for (key, tokens) in [
                (
                    "KindOf",
                    if value.kind_of.is_empty() {
                        vec!["NONE".into()]
                    } else {
                        value.kind_of.iter().cloned().collect()
                    },
                ),
                (
                    "IsTrainable",
                    vec![if value.trainable {
                        "Yes".into()
                    } else {
                        "No".into()
                    }],
                ),
            ] {
                let raw = format!("{key} = {}", tokens.join(" "));
                let mut fields = vec![key.into()];
                fields.extend(tokens);
                lines.push(ContentLine {
                    line: declaration.line,
                    tokens: fields,
                    raw,
                    assigned: true,
                    depth: Some(0),
                });
            }
            let end = declaration
                .lines
                .last()
                .ok_or("effective object End missing")?;
            lines.push(copy(end, 0));
            declaration.lines = lines;
        }
    }
    Ok(())
}

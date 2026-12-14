//! Shared launch argument validation. Only the diagnostic entry point supplies extra flags.
use std::error::Error;

pub fn validate(
    arguments: &[String],
    accepts_extra: fn(&str) -> bool,
) -> Result<(), Box<dyn Error>> {
    let overlays: Vec<_> = arguments
        .iter()
        .filter_map(|argument| argument.strip_prefix("--content-overlay="))
        .collect();
    if overlays.len() > 1 || overlays.iter().any(|path| path.is_empty()) {
        return Err("Select exactly one nonempty content overlay path".into());
    }
    if !overlays.is_empty()
        && arguments.iter().any(|argument| {
            argument.starts_with("--verify-") || argument.starts_with("--benchmark-")
        })
    {
        return Err(
            "Content overlays currently support windowed playtests, captures and profiles only"
                .into(),
        );
    }
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--game-root" {
            let path = arguments.next().ok_or("--game-root requires a path")?;
            if path.is_empty() || path.starts_with("--") {
                return Err("--game-root requires a nonempty path".into());
            }
            continue;
        }
        if argument == "--fullscreen" || argument.eq_ignore_ascii_case("-noshellmap") {
            continue;
        }
        if argument.starts_with("--game-root=") {
            continue;
        }
        if argument.starts_with("--content-overlay=") {
            continue;
        }
        if !accepts_extra(argument) {
            return Err(format!("Unknown argument: {argument}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;
    use crate::validation;

    #[test]
    fn ordinary_launch_accepts_content_selection_and_rejects_validation_modes() {
        let normal = [
            "--game-root",
            "/private/My Game",
            "--content-overlay=chosen",
        ]
        .map(str::to_owned);
        assert!(validate(&normal, |_| false).is_ok());
        for flag in validation::INSTALLED_CHECKS
            .iter()
            .chain(validation::PERFORMANCE_CHECKS)
            .chain(validation::CAPTURE_FLAGS)
        {
            let arguments = [(*flag).to_owned()];
            assert!(validate(&arguments, |_| false).is_err(), "{flag}");
            assert!(validate(&arguments, validation::accepts).is_ok(), "{flag}");
        }
    }

    #[test]
    fn game_root_arguments_preserve_paths_and_reject_missing_values() {
        for arguments in [
            vec!["--game-root", "/private/My Game"],
            vec!["--game-root=/private/My Game"],
            vec!["--game-root", "/private/My Game", "--verify-skirmish"],
        ] {
            assert!(
                validate(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    validation::accepts
                )
                .is_ok()
            );
        }
        for arguments in [
            vec!["--game-root"],
            vec!["--game-root", ""],
            vec!["--game-root", "--verify-skirmish"],
            vec!["--game-root=/private/game", "--unknown-option"],
        ] {
            assert!(
                validate(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    validation::accepts
                )
                .is_err()
            );
        }
    }

    #[test]
    fn content_overlay_selection_cannot_be_duplicated_empty_or_silently_ignored() {
        for arguments in [
            vec!["--content-overlay=output/content-overlays/chosen"],
            vec![
                "--content-overlay=output/content-overlays/chosen",
                "--options-capture",
            ],
        ] {
            assert!(
                validate(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    validation::accepts
                )
                .is_ok()
            );
        }
        for arguments in [
            vec!["--content-overlay="],
            vec!["--content-overlay=one", "--content-overlay=two"],
            vec!["--content-overlay=chosen", "--verify-skirmish"],
            vec!["--content-overlay=chosen", "--benchmark-skirmish"],
        ] {
            assert!(
                validate(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    validation::accepts
                )
                .is_err()
            );
        }
    }
}

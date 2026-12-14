mod arguments;
mod content;
mod control_bar;
mod diagnostics;
mod effects;
mod hud;
mod input;
mod model_animation;
mod models;
mod persistence;
mod playtest;
mod playtest_ui;
mod playtest_view;
mod render;
mod settings;
mod skirmish_data;
mod source_audio;
mod source_texture;
#[cfg(any(test, local_validation))]
mod validation;
mod world;

#[cfg(not(local_validation))]
use std::error::Error;
use std::process::ExitCode;
#[cfg(local_validation)]
use validation::run;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Generals Rust: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(local_validation))]
fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if arguments.iter().any(|arg| arg == "--help") {
        println!(
            "Zero Hour Recast\nNo flags: open the game\nGame files: --game-root PATH\nContent selection: --content-overlay=PATH"
        );
        return Ok(());
    }
    arguments::validate(&arguments, |_| false)?;
    let root = generals_assets::game_root()?;
    std::fs::create_dir_all(root.join("output"))?;
    let overlay = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--content-overlay="));
    playtest::run(&root, overlay.map(std::path::Path::new))
}

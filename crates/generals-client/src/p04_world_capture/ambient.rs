//! Actual original Seaside Drawable override, original samples and progressing sink.
use crate::source_audio::FiringAudioInspection;
use generals_sim::skirmish::Skirmish;
use std::error::Error;

pub(super) const IMAGE: &str = "p04-trawler-ambient.png";

fn binding(game: &Skirmish) -> Result<(usize, usize), Box<dyn Error>> {
    let mut selected = game
        .map_ambient()
        .iter()
        .enumerate()
        .filter(|(_, placement)| placement.name.as_deref() == Some("Amb_UrbanDocksBouy"));
    let (ordinal, placement) = selected
        .next()
        .ok_or("Seaside lacks its original trawler sound override")?;
    if selected.next().is_some() {
        return Err("Seaside trawler override must be unique".into());
    }
    let (actor, _, _, _) = game
        .map_ambient_object(&placement.object)
        .ok_or("original trawler ambient owner disappeared")?;
    let actor = actor.ok_or("trawler override is not attached to its actual native Object")?;
    if game.catalog[game.entities[actor].type_index].name != "BoatFishingTrowler" {
        return Err("Seaside buoy override belongs to a different original Object".into());
    }
    Ok((ordinal, actor))
}

pub(super) fn target(game: &Skirmish) -> Result<usize, Box<dyn Error>> {
    binding(game).map(|(_, actor)| actor)
}

pub(super) fn audible(
    game: &Skirmish,
    audio: &FiringAudioInspection,
) -> Result<bool, Box<dyn Error>> {
    let (ordinal, actor) = binding(game)?;
    let event = format!(" CUSTOM {ordinal} Amb_UrbanDocksBouy");
    Ok(audio.event_played(Some(actor), &event))
}

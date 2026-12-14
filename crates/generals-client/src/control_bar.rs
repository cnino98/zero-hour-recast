mod strings;

use crate::settings::skirmish_preferences;
pub use strings::strings;
mod command_data;
use crate::playtest_ui::{UI_DESIGN_HEIGHT, UI_DESIGN_WIDTH};
use crate::source_texture;
#[cfg(test)]
use command_data::{battle_plan_option, required_upgrade};
use command_data::{command_details, native_power_action, object_ui, read_command};
#[cfg(all(test, local_validation))]
use command_data::{command_option, fire_weapon_action, special_power_action};

mod cancellation;
mod factions;
#[cfg(test)]
#[cfg(local_validation)]
mod general_fire_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/control_bar/general_fire_tests.rs"
    ));
}
pub use factions::FactionChoice;
pub mod font_data;
mod garrison;
#[cfg(all(test, local_validation))]
mod general_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/control_bar/general_tests.rs"
    ));
}
pub mod credits;
pub mod honors;
mod image_sampling;
pub mod library;
pub mod loading;
mod name_entry;
pub mod observer;
pub mod ocl_timer;
pub mod options;
pub mod power_shortcuts;
mod promotions;
pub mod results;
pub mod tooltips;
use bevy::prelude::*;
use generals_assets::{
    content::{self, ContentFile, ContentLine, Declaration},
    virtual_assets::VirtualAssets,
};
use generals_sim::skirmish::UnitType;
pub use promotions::{Promotions, ScienceButton};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    path::Path,
};

// CSF decoder admission limits; these bound input allocation, not game rules.
const MAX_CSF_LABELS: usize = 100_000;
const MAX_CSF_VARIANTS: usize = 64;

#[derive(Resource)]
pub struct UiData {
    pub hud: crate::render::frame_stats::Style,
    pub honors: honors::Data,
    pub tooltips: tooltips::Data,
    pub hotkey_color: Color,
    pub window_fonts: font_data::Data,
    pub starting_cash: Vec<u32>,
    pub default_starting_cash: u32,
    pub default_game_speed: u8,
    pub observer: observer::Data,
    pub options: options::Data,
    pub loading: loading::Data,
    pub preferences: skirmish_preferences::Preferences,
    pub name_entry: name_entry::Entry,
    pub map_title: String,
    pub map_preview: String,
    pub map_extent: Vec2,
    pub map_starts: Vec<Vec2>,
    pub color_labels: Vec<String>,
    pub schemes: Vec<Scheme>,
    pub promotions: Promotions,
    pub results: results::Results,
    pub library: library::Data,
    pub replay_controls: crate::playtest_ui::replay_controls::Data,
    pub credits: credits::Data,
    pub units: Vec<UnitUi>,
    pub cancel_construction: Command,
    pub ocl_timer: Option<ocl_timer::Data>,
    pub power_shortcuts: Option<power_shortcuts::Data>,
    pub windows: BTreeMap<String, Rect>,
    pub labels: BTreeMap<String, String>,
    pub factions: Vec<FactionChoice>,
    pub random_factions: Vec<generals_sim::skirmish::Faction>,
    pub faction_max_display: BTreeMap<usize, usize>,
    pub font: Option<Font>,
    pub font_handle: Handle<Font>,
    pub serif_font: Option<Font>,
    pub serif_handle: Handle<Font>,
    pub power_base: f32,
    pub power_intervals: f32,
    pub power_yellow: i16,
    pub textures: BTreeMap<String, Image>,
    pub handles: BTreeMap<String, Handle<Image>>,
    texture_sizes: BTreeMap<String, Vec2>,
    pictures: BTreeMap<String, Picture>,
}

pub struct Scheme {
    pub command_marker: Option<String>,
    pub background: String,
    pub area: Rect,
    pub money: Rect,
    pub power: Rect,
    pub options_area: Rect,
    pub attack_area: Rect,
    pub attack: [String; 2],
    pub options: [String; 3],
    pub worker_area: Rect,
    pub worker: [String; 4],
    pub logo: String,
    pub general_area: Rect,
    pub general: [String; 4],
    pub science_background: String,
    pub clock_color: Vec4,
}

pub struct UnitUi {
    pub structure_inventory: bool,
    pub commands: Vec<Command>,
    pub upgraded_commands: Vec<(String, Vec<Command>)>,
    pub named_commands: Vec<(String, Vec<Command>)>,
    pub portrait: String,
    pub button_image: String,
    pub name: String,
}

pub struct Command {
    pub name: String,
    pub slot: usize,
    pub action: CommandAction,
    pub accelerator: Option<char>,
    pub label_hotkey: Option<usize>,
    pub multi_select: bool,
    pub image: String,
    pub label: String,
    pub description: String,
    pub purchased_description: String,
    pub conflicting_description: String,
    pub sciences: Vec<String>,
    pub required_upgrade: Option<RequiredUpgrade>,
}

pub enum RequiredUpgrade {
    Player(String),
    Object(String),
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum CommandAction {
    Produce(usize),
    Stop,
    AttackMove,
    Guard,
    GuardFlying,
    Rally,
    CashHack,
    HackInternet,
    DisableBuilding,
    Hack(usize),
    Cleanup,
    FireWeapon(usize),
    FireWeaponAtSelf(usize),
    FireWeaponAtObject(usize),
    ClearMines(usize),
    SnipeVehicle(usize),
    BurtonKnife,
    BurtonCharge(generals_sim::skirmish::special_ability::BurtonCharge),
    BurtonDetonate,
    BombTruckDisguise,
    BombTruckDetonate,
    CarBomb,
    Hijack,
    HelixBomb,
    Sabotage,
    EmergencyRepair,
    SpectreGunship,
    AirForceSpectreGunship,
    NativePower(PowerCommand),
    CancelConstruction,
    Sell,
    DetonateFake,
    Research(usize),
    Capture,
    Evacuate,
    CombatDrop,
    ExitContainer(usize),
    SwitchWeapon(usize),
    Overcharge,
    LaserLock,
    BattlePlan(generals_sim::skirmish::battle_plan::Plan),
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct PowerCommand {
    #[serde(deserialize_with = "crate::input::commands::snapshot::power")]
    pub name: crate::input::commands::snapshot::PowerName,
    pub aim: PowerAim,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum PowerAim {
    Immediate,
    Location,
    Object,
    Construct(usize),
}

pub fn supported_power(name: &str) -> Option<&'static str> {
    [
        "SpecialPowerSpySatellite",
        "SpecialPowerSpyDrone",
        "SuperweaponCIAIntelligence",
        "SuperweaponParadropAmerica",
        "SuperweaponA10ThunderboltMissileStrike",
        "SuperweaponDaisyCutter",
        "SuperweaponLeafletDrop",
        "SuperweaponParticleUplinkCannon",
        "SuperweaponArtilleryBarrage",
        "SuperweaponClusterMines",
        "SuperweaponChinaCarpetBomb",
        "Early_SuperweaponChinaCarpetBomb",
        "SuperweaponEMPPulse",
        "SuperweaponFrenzy",
        "SuperweaponNeutronMissile",
        "SuperweaponScudStorm",
        "SuperweaponRebelAmbush",
        "SuperweaponAnthraxBomb",
        "SuperweaponGPSScrambler",
        "SuperweaponSneakAttack",
        "SpecialPowerRadarVanScan",
        "SpecialAbilityBoobyTrap",
        "SpecialAbilityTankHunterTNTAttack",
        "AirF_SuperweaponA10ThunderboltMissileStrike",
        "AirF_SuperweaponCarpetBomb",
        "Early_SuperweaponEmergencyRepair",
        "Early_SuperweaponFrenzy",
        "Early_SuperweaponLeafletDrop",
        "Infa_SuperweaponInfantryParadrop",
        "Tank_SuperweaponTankParadrop",
        "Nuke_SuperweaponNeutronMissile",
        "Nuke_SuperweaponChinaCarpetBomb",
        "Slth_SuperweaponGPSScrambler",
    ]
    .into_iter()
    .find(|power| *power == name)
}

pub fn supports_radius_power(name: &str) -> bool {
    supported_power(name).is_some()
        || matches!(
            name,
            "SuperweaponEmergencyRepair"
                | "SuperweaponSpectreGunship"
                | "AirF_SuperweaponSpectreGunship"
        )
}

impl CommandAction {
    pub const fn power(self) -> Option<&'static str> {
        match self {
            Self::CashHack => Some("SuperweaponCashHack"),
            Self::EmergencyRepair => Some("SuperweaponEmergencyRepair"),
            Self::SpectreGunship => Some("SuperweaponSpectreGunship"),
            Self::AirForceSpectreGunship => Some("AirF_SuperweaponSpectreGunship"),
            Self::NativePower(power) => Some(power.name),
            _ => None,
        }
    }

    pub const fn product(self) -> Option<usize> {
        if let Self::Produce(index) = self {
            Some(index)
        } else {
            None
        }
    }

    pub const fn power_command(self) -> Option<PowerCommand> {
        if let Self::NativePower(power) = self {
            return Some(power);
        }
        if let Some(name) = self.power() {
            let aim = if matches!(self, Self::CashHack) {
                PowerAim::Object
            } else {
                PowerAim::Location
            };
            return Some(PowerCommand { name, aim });
        }
        None
    }
}

struct Picture {
    texture: String,
    rect: Rect,
    uv: Rect,
    status: String,
}

impl Picture {
    fn atlas_rect(&self, size: Vec2) -> Rect {
        Rect::from_corners(self.uv.min * size, self.uv.max * size)
    }

    fn sampling_rect(&self, size: Vec2) -> Rect {
        let region = self.atlas_rect(size);
        let origin = region.min.floor();
        Rect::from_corners(region.min - origin, region.max - origin)
    }
}

impl UiData {
    pub fn faction_label(&self, faction: generals_sim::skirmish::Faction) -> &str {
        &self
            .factions
            .iter()
            .find(|choice| choice.faction == faction)
            .expect("selected faction has a source-eligible PlayerTemplate")
            .label
    }

    pub fn source_faction_index(&self, faction: generals_sim::skirmish::Faction) -> usize {
        self.factions
            .iter()
            .position(|choice| choice.faction == faction)
            .expect("playable source faction has interface data")
    }

    pub const fn ocl_timer(&self) -> &ocl_timer::Data {
        self.ocl_timer
            .as_ref()
            .expect("match control bar OCL timer")
    }

    pub fn commands(&self, game: &generals_sim::skirmish::Skirmish, id: usize) -> &[Command] {
        let ui = &self.units[game.entities[id].type_index];
        if let Some(name) = game.entities[id].command_set_override() {
            return &ui
                .named_commands
                .iter()
                .find(|(set, _)| set == name)
                .expect("loaded source command-set override")
                .1;
        }
        ui.upgraded_commands
            .iter()
            .find(|(trigger, _)| game.object_has_upgrade(id, trigger))
            .map_or(&ui.commands, |(_, commands)| commands)
    }

    pub fn image(&self, name: &str) -> ImageNode {
        let name = name.to_ascii_lowercase();
        let picture = &self.pictures[&name];
        assert!(
            picture.status == "NONE",
            "rotated mapped image requires the original UV material: {name}"
        );
        ImageNode {
            image: self.handles[&image_sampling::key(&name)].clone(),
            rect: Some(picture.sampling_rect(self.texture_sizes[&picture.texture])),
            image_mode: NodeImageMode::Stretch,
            ..default()
        }
    }

    pub fn optional_image(&self, name: &str) -> Option<ImageNode> {
        let picture = self.pictures.get(&name.to_ascii_lowercase())?;
        self.handles.get(&picture.texture)?;
        Some(self.image(name))
    }

    /// Helpbox drawing retains the original atlas UVs, including filtered edges.
    pub(crate) fn command_popup_image(&self, name: &str) -> ImageNode {
        let picture = &self.pictures[&name.to_ascii_lowercase()];
        assert!(
            picture.status == "NONE",
            "command popup image must not be rotated"
        );
        ImageNode {
            image: self.handles[&picture.texture].clone(),
            rect: Some(picture.atlas_rect(self.texture_sizes[&picture.texture])),
            image_mode: NodeImageMode::Stretch,
            ..default()
        }
    }

    pub fn icon(&self, name: &str) -> crate::playtest_ui::PromotionIcon {
        let picture = &self.pictures[&name.to_ascii_lowercase()];
        let texture = &self.handles[&picture.texture];
        crate::playtest_ui::PromotionIcon {
            uv_rect: Vec4::new(
                picture.uv.min.x,
                picture.uv.min.y,
                picture.uv.max.x,
                picture.uv.max.y,
            ),
            state: Vec4::new(
                0.0,
                1.0,
                -1.0,
                if picture.status == "ROTATED_90_CLOCKWISE" {
                    1.0
                } else {
                    0.0
                },
            ),
            clock_color: Vec4::ZERO,
            image: texture.clone(),
        }
    }

    pub fn label<'a>(&'a self, name: &'a str) -> &'a str {
        self.labels
            .get(&name.to_ascii_lowercase())
            .map_or(name, String::as_str)
    }

    pub fn image_size(&self, name: &str) -> Vec2 {
        let picture = &self.pictures[&name.to_ascii_lowercase()];
        let size = picture.rect.size();
        if picture.status == "ROTATED_90_CLOCKWISE" {
            Vec2::new(size.y, size.x)
        } else {
            size
        }
    }
}

#[cfg(local_validation)]
pub fn load(
    assets: &VirtualAssets,
    catalog: &[UnitType],
    options: &Path,
) -> Result<UiData, Box<dyn Error>> {
    load_for_map(assets, catalog, options, None)
}

pub fn load_shell(assets: &VirtualAssets, options: &Path) -> Result<UiData, Box<dyn Error>> {
    load_ui(assets, None, options, None)
}

pub fn load_for_map(
    assets: &VirtualAssets,
    catalog: &[UnitType],
    options: &Path,
    map_path: Option<&str>,
) -> Result<UiData, Box<dyn Error>> {
    load_ui(assets, Some(catalog), options, map_path)
}

fn load_ui(
    assets: &VirtualAssets,
    catalog: Option<&[UnitType]>,
    options: &Path,
    map_path: Option<&str>,
) -> Result<UiData, Box<dyn Error>> {
    let labels = ui_labels(assets, map_path)?;
    let (factions, random_factions) = factions::load(assets, &labels)?;
    let schemes = load_schemes(assets)?;
    let windows = menu_windows(assets)?;
    let (units, ocl_timer, bomb_icons) = catalog_ui(assets, catalog, &labels)?;
    let cancel_construction = cancellation::load(assets, &labels)?;
    let power_shortcuts = catalog
        .map(|catalog| power_shortcuts::load(assets, catalog, &labels, &factions))
        .transpose()?;
    let promotions = load_promotions(assets, &labels, options, &windows, &factions)?;
    let pictures = mapped_images(assets)?;
    let results = results::load(assets, &labels)?;
    let mut window_fonts = font_data::Data::load(assets, options)?;
    let credits = credits::Data::load(assets, &labels, &mut window_fonts)?;
    let library = library::Data::load(assets, &labels)?;
    let replay_controls = crate::playtest_ui::replay_controls::Data::load(assets, &labels)?;
    let honors = honors::load(assets, &labels)?;
    let observer = observer::load(assets, &labels)?;
    let options_menu = options::Data::load(assets, &labels)?;
    let loading = loading::Data::load(assets, &labels)?;
    let veterancy = crate::hud::veterancy_feedback::load(assets)?;
    let money_crates = crate::hud::income::map_crates::load(assets)?;
    let images = results
        .images()
        .chain(library.images())
        .chain(mapped_replay_images(&replay_controls, &pictures))
        .chain(observer.images())
        .chain(options_menu.images())
        .chain(veterancy.images())
        .chain(money_crates.images())
        .chain(loading.images())
        .chain(honors::IMAGES.iter().copied());
    let match_images = match_ui_images(
        power_shortcuts.as_ref(),
        bomb_icons.as_ref(),
        ocl_timer.as_ref(),
    );
    let textures = textures(
        assets,
        &schemes,
        &units,
        &promotions,
        images.chain(match_images),
        &pictures,
        &cancel_construction,
    )?;
    let global = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let game_data = &find(&global, "GameData", "")?.lines;
    let (power_base, power_intervals, power_yellow) = power_rules(game_data)?;
    let (starting_cash, default_starting_cash, default_game_speed) = starting_options(assets)?;
    Ok(UiData {
        hud: crate::render::frame_stats::Style::load(assets)?,
        window_fonts,
        credits,
        starting_cash,
        default_starting_cash,
        default_game_speed,
        observer,
        options: options_menu,
        loading,
        preferences: skirmish_preferences::Preferences::load(options, default_game_speed)?,
        honors,
        tooltips: tooltips::load(assets, &labels)?,
        hotkey_color: tooltips::hotkey_color(game_data)?,
        name_entry: name_entry::load(assets, &labels)?,
        map_title: String::new(),
        map_preview: String::new(),
        map_extent: Vec2::ZERO,
        map_starts: Vec::new(),
        color_labels: color_labels(assets, &labels)?,
        schemes,
        promotions,
        results,
        library,
        replay_controls,
        units,
        cancel_construction,
        ocl_timer,
        power_shortcuts,
        windows,
        labels: labels
            .into_iter()
            .map(|(key, value)| (key, value.replace('&', "")))
            .collect(),
        factions,
        random_factions,
        faction_max_display: factions::display_limits(assets)?,
        font: Some(crate::render::fonts::load("Arial", false)?),
        font_handle: Handle::default(),
        serif_font: Some(crate::render::fonts::load("Times New Roman", false)?),
        serif_handle: Handle::default(),
        power_base,
        power_intervals,
        power_yellow,
        texture_sizes: texture_dimensions(&textures),
        textures,
        handles: BTreeMap::new(),
        pictures,
    })
}

fn mapped_replay_images<'a>(
    controls: &'a crate::playtest_ui::replay_controls::Data,
    pictures: &'a BTreeMap<String, Picture>,
) -> impl Iterator<Item = &'a str> {
    // Native draw data accepts a null mapped-image lookup. ReplayControl's
    // shipped PushButton* placeholders are absent from the installed catalog.
    controls
        .images()
        .filter(|name| pictures.contains_key(&name.to_ascii_lowercase()))
}

fn starting_options(assets: &VirtualAssets) -> Result<(Vec<u32>, u32, u8), Box<dyn Error>> {
    let (cash, default_cash) =
        starting_money(&content::scan(assets.read("data/ini/multiplayer.ini")?)?)?;
    let speed = game_speed(assets)?;
    Ok((cash, default_cash, speed))
}

type CatalogUi = (
    Vec<UnitUi>,
    Option<ocl_timer::Data>,
    Option<crate::hud::sticky_bomb_icons::Art>,
);

fn catalog_ui(
    assets: &VirtualAssets,
    catalog: Option<&[UnitType]>,
    labels: &BTreeMap<String, String>,
) -> Result<CatalogUi, Box<dyn Error>> {
    Ok(if let Some(catalog) = catalog {
        (
            object_ui(assets, catalog, labels)?,
            Some(ocl_timer::load(assets, catalog, labels)?),
            Some(crate::hud::sticky_bomb_icons::load(assets)?),
        )
    } else {
        (Vec::new(), None, None)
    })
}

fn texture_dimensions(textures: &BTreeMap<String, Image>) -> BTreeMap<String, Vec2> {
    textures
        .iter()
        .map(|(name, image)| (name.clone(), image.size_f32()))
        .collect()
}

fn match_ui_images<'a>(
    shortcuts: Option<&'a power_shortcuts::Data>,
    bombs: Option<&'a crate::hud::sticky_bomb_icons::Art>,
    ocl: Option<&'a ocl_timer::Data>,
) -> impl Iterator<Item = &'a str> {
    shortcuts
        .into_iter()
        .flat_map(power_shortcuts::Data::images)
        .chain(
            bombs
                .into_iter()
                .flat_map(crate::hud::sticky_bomb_icons::Art::images),
        )
        .chain(
            ocl.into_iter()
                .flat_map(|timer| [timer.sell.image.as_str(), timer.rally.image.as_str()]),
        )
}

fn ui_labels(
    assets: &VirtualAssets,
    map_path: Option<&str>,
) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let mut labels = strings(&assets.read("data/english/generals.csf")?.bytes)?;
    if let Some(path) = map_path {
        crate::content::world_data::map_labels(assets, path, &mut labels)?;
    }
    if !labels.contains_key("gui:addcash") {
        return Err("missing original floating income label".into());
    }
    Ok(labels)
}

fn load_promotions(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
    options: &Path,
    windows: &BTreeMap<String, Rect>,
    factions: &[FactionChoice],
) -> Result<Promotions, Box<dyn Error>> {
    let promotions = promotions::load(assets, labels, options, factions)?;
    for button in promotions.buttons.iter().flatten() {
        if !windows.contains_key(&button.window) {
            return Err(
                format!("promotion button has no original window {}", button.window).into(),
            );
        }
    }
    Ok(promotions)
}

fn load_schemes(assets: &VirtualAssets) -> Result<Vec<Scheme>, Box<dyn Error>> {
    let scheme_file = content::scan(assets.read("data/ini/controlbarscheme.ini")?)?;
    let mut schemes = Vec::new();
    for name in ["America8x6", "China8x6", "GLA8x6", "Observer8x6"] {
        schemes.push(
            scheme(find(&scheme_file, "ControlBarScheme", name)?)
                .map_err(|error| format!("ControlBarScheme {name}: {error}"))?,
        );
    }
    Ok(schemes)
}

fn game_speed(assets: &VirtualAssets) -> Result<u8, Box<dyn Error>> {
    let global = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    Ok(value(
        &find(&global, "GameData", "")?.lines,
        0,
        "FramesPerSecondLimit",
    )?
    .parse::<u8>()?
    .clamp(
        skirmish_preferences::MIN_GAME_SPEED,
        skirmish_preferences::UNLIMITED_GAME_SPEED,
    ))
}

fn mapped_images(assets: &VirtualAssets) -> Result<BTreeMap<String, Picture>, Box<dyn Error>> {
    // ImageCollection::load loads TextureSize_512 first, then HandCreated overrides.
    let mut pictures = BTreeMap::new();
    for directory in [
        "data/ini/mappedimages/texturesize_512",
        "data/ini/mappedimages/handcreated",
    ] {
        for path in assets.list(directory)? {
            if !std::path::Path::new(&path)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("ini"))
            {
                continue;
            }
            for declaration in content::scan(assets.read(&path)?)?.declarations {
                if declaration.kind != "MappedImage" {
                    continue;
                }
                pictures.insert(
                    declaration.name.to_ascii_lowercase(),
                    picture(&declaration).map_err(|error| {
                        format!("{path}: MappedImage {}: {error}", declaration.name)
                    })?,
                );
            }
        }
    }
    Ok(pictures)
}

fn textures<'a>(
    assets: &VirtualAssets,
    schemes: &[Scheme],
    units: &[UnitUi],
    promotions: &Promotions,
    window_images: impl Iterator<Item = &'a str>,
    pictures: &BTreeMap<String, Picture>,
    cancel_construction: &Command,
) -> Result<BTreeMap<String, Image>, Box<dyn Error>> {
    let mut needed = BTreeSet::new();
    needed.insert(cancel_construction.image.clone());
    needed.insert("HeroReticle".into());
    needed.extend(window_images.map(str::to_owned));
    for scheme in schemes {
        needed.extend(scheme.command_marker.iter().cloned());
        needed.extend([scheme.background.clone(), scheme.logo.clone()]);
        needed.extend(scheme.options.iter().cloned());
        needed.extend(scheme.attack.iter().cloned());
        needed.extend(scheme.worker.iter().cloned());
        needed.extend(scheme.general.iter().cloned());
        needed.insert(scheme.science_background.clone());
    }
    for unit in units {
        needed.insert(unit.portrait.clone());
        needed.insert(unit.button_image.clone());
        needed.extend(
            unit.commands
                .iter()
                .chain(
                    unit.upgraded_commands
                        .iter()
                        .flat_map(|(_, commands)| commands),
                )
                .chain(
                    unit.named_commands
                        .iter()
                        .flat_map(|(_, commands)| commands),
                )
                .map(|command| command.image.clone()),
        );
    }
    needed.remove("");
    for button in promotions.buttons.iter().flatten() {
        needed.insert(button.image.clone());
    }
    needed.extend(menu_images().map(str::to_owned));
    for state in ["", "-HiLite", "-Pushed", "-Disabled"] {
        for part in ["Left", "Middle", "Right"] {
            needed.insert(format!("Buttons{state}-{part}"));
        }
    }
    let mut textures = BTreeMap::new();
    for name in needed {
        let picture = pictures
            .get(&name.to_ascii_lowercase())
            .ok_or_else(|| format!("missing mapped image {name}"))?;
        if !matches!(picture.status.as_str(), "NONE" | "ROTATED_90_CLOCKWISE") {
            return Err(format!("unsupported image status {} for {name}", picture.status).into());
        }
        if !textures.contains_key(&picture.texture) {
            textures.insert(
                picture.texture.clone(),
                source_texture::load(assets, &picture.texture)?,
            );
        }
    }
    // positionStartSpots permits an absent original UnknownMap image.
    if let Some(picture) = pictures.get("unknownmap")
        && !textures.contains_key(&picture.texture)
        && let Ok(image) = source_texture::load(assets, &picture.texture)
    {
        textures.insert(picture.texture.clone(), image);
    }
    image_sampling::cache(assets, &mut textures, pictures)?;
    Ok(textures
        .into_iter()
        .map(|(name, image)| (name, crate::render::source_ui::encoded_image(image)))
        .collect())
}

fn power_rules(lines: &[ContentLine]) -> Result<(f32, f32, i16), Box<dyn Error>> {
    // GlobalData constructor defaults, overridden only when installed GameData specifies them.
    let base = optional_value(lines, "PowerBarBase")?.map_or(Ok(7.0), str::parse::<f32>)?;
    let intervals =
        optional_value(lines, "PowerBarIntervals")?.map_or(Ok(3.0), str::parse::<f32>)?;
    let yellow = optional_value(lines, "PowerBarYellowRange")?.map_or(Ok(5), str::parse::<i16>)?;
    if !base.is_finite() || base <= 1.0 || !intervals.is_finite() || intervals <= 0.0 {
        return Err("invalid source power display scale".into());
    }
    Ok((base, intervals, yellow))
}

fn object_art(lines: &[ContentLine]) -> Result<[String; 2], Box<dyn Error>> {
    // ThingTemplate's INI::parseAsciiString assignments take the latest line.
    let read = |key| {
        crate::skirmish_data::field(lines, 0, key)
            .map(crate::skirmish_data::scalar)
            .transpose()
            .map(|value| value.unwrap_or_default().to_owned())
    };
    Ok([read("SelectPortrait")?, read("ButtonImage")?])
}

fn object_display_name(
    lines: &[ContentLine],
    labels: &BTreeMap<String, String>,
) -> Result<String, Box<dyn Error>> {
    // ThingTemplate starts empty. INI::parseAndTranslateLabel consumes one token;
    // original GenericTree has an additional OPTIMIZED_TREE token on this line.
    let Some(line) = crate::skirmish_data::field(lines, 0, "DisplayName") else {
        return Ok(String::new());
    };
    let label = line.tokens.get(1).ok_or("empty object DisplayName")?;
    translate(labels, label)
}

fn optional_value<'a>(
    lines: &'a [ContentLine],
    key: &str,
) -> Result<Option<&'a str>, Box<dyn Error>> {
    if lines
        .iter()
        .any(|line| line.depth == Some(0) && line.tokens.first().is_some_and(|token| token == key))
    {
        Ok(Some(value(lines, 0, key)?))
    } else {
        Ok(None)
    }
}

fn find<'a>(
    file: &'a ContentFile,
    kind: &str,
    name: &str,
) -> Result<&'a Declaration, Box<dyn Error>> {
    let mut matches = file
        .declarations
        .iter()
        .filter(|item| item.kind == kind && item.name == name);
    let item = matches
        .next()
        .ok_or_else(|| format!("missing {kind} {name}"))?;
    if matches.next().is_some() {
        return Err(format!("ambiguous {kind} {name}").into());
    }
    Ok(item)
}

fn field<'a>(
    lines: &'a [ContentLine],
    depth: u32,
    key: &str,
) -> Result<&'a [String], Box<dyn Error>> {
    let mut matches = lines.iter().filter(|line| {
        line.depth == Some(depth) && line.tokens.first().is_some_and(|name| name == key)
    });
    let line = matches
        .next()
        .ok_or_else(|| format!("missing UI field {key}"))?;
    if matches.next().is_some() {
        return Err(format!("ambiguous UI field {key}").into());
    }
    Ok(&line.tokens[1..])
}

fn value<'a>(lines: &'a [ContentLine], depth: u32, key: &str) -> Result<&'a str, Box<dyn Error>> {
    let [value] = field(lines, depth, key)? else {
        return Err(format!("invalid UI scalar {key}").into());
    };
    Ok(value)
}

fn coord(tokens: &[String], key: &str) -> Result<f32, Box<dyn Error>> {
    let prefix = format!("{key}:");
    // INI::getNextSubToken permits whitespace after the colon.
    let (index, number) = tokens
        .iter()
        .enumerate()
        .find_map(|(index, token)| token.strip_prefix(&prefix).map(|value| (index, value)))
        .ok_or_else(|| format!("missing UI coordinate {key}"))?;
    let number = if number.is_empty() {
        tokens
            .get(index + 1)
            .map(String::as_str)
            .ok_or_else(|| format!("missing UI coordinate value {key}"))?
    } else {
        number
    };
    Ok(f32::from(number.parse::<u16>().map_err(|error| {
        format!("invalid UI coordinate {key}:{number}: {error}")
    })?))
}

fn point(tokens: &[String]) -> Result<Vec2, Box<dyn Error>> {
    Ok(Vec2::new(coord(tokens, "X")?, coord(tokens, "Y")?))
}

fn area(lines: &[ContentLine], name: &str) -> Result<Rect, Box<dyn Error>> {
    Ok(Rect::from_corners(
        point(field(lines, 0, &format!("{name}UL"))?)?,
        point(field(lines, 0, &format!("{name}LR"))?)?,
    ))
}

fn states(lines: &[ContentLine], name: &str) -> Result<[String; 3], Box<dyn Error>> {
    Ok([
        value(lines, 0, &format!("{name}Enable"))?.into(),
        value(lines, 0, &format!("{name}Hightlited"))?.into(),
        value(lines, 0, &format!("{name}Pushed"))?.into(),
    ])
}

fn scheme(declaration: &Declaration) -> Result<Scheme, Box<dyn Error>> {
    let lines = &declaration.lines;
    if point(field(lines, 0, "ScreenCreationRes")?)? != Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT)
    {
        return Err("unsupported control bar source resolution".into());
    }
    let position = point(field(lines, 1, "Position")?)?;
    let size = point(field(lines, 1, "Size")?)?;
    Ok(Scheme {
        command_marker: command_marker(lines)?,
        background: value(lines, 1, "ImageName")?.into(),
        area: Rect::from_corners(position, position + size),
        money: area(lines, "Money")?,
        power: area(lines, "PowerBar")?,
        options_area: area(lines, "Options")?,
        attack_area: area(lines, "UAttack")?,
        attack: [
            value(lines, 0, "UAttackButtonEnable")?.into(),
            value(lines, 0, "UAttackButtonHightlited")?.into(),
        ],
        options: states(lines, "OptionsButton")?,
        worker_area: area(lines, "Worker")?,
        worker: {
            let [enabled, highlighted, pushed] = states(lines, "IdleWorkerButton")?;
            [
                enabled,
                highlighted,
                pushed,
                value(lines, 0, "IdleWorkerButtonDisabled")?.into(),
            ]
        },
        logo: value(lines, 0, "RightHUDImage")?.into(),
        general_area: area(lines, "General")?,
        general: {
            let [enabled, highlighted, pushed] = states(lines, "GeneralButton")?;
            [
                enabled,
                highlighted,
                pushed,
                value(lines, 0, "GeneralButtonDisabled")?.into(),
            ]
        },
        science_background: value(lines, 0, "PowerPurchaseImage")?.into(),
        clock_color: {
            let color = field(lines, 0, "BuildUpClockColor")?;
            Vec4::new(
                coord(color, "R")?,
                coord(color, "G")?,
                coord(color, "B")?,
                coord(color, "A")?,
            ) / 255.0
        },
    })
}

fn command_marker(lines: &[ContentLine]) -> Result<Option<String>, Box<dyn Error>> {
    let Some(line) = lines.iter().find(|line| {
        line.depth == Some(0)
            && line
                .tokens
                .first()
                .is_some_and(|key| key == "CommandMarkerImage")
    }) else {
        // ControlBarScheme starts with a null image; updateSlotExitImage then
        // leaves the command's own image intact.
        return Ok(None);
    };
    let [_, name] = line.tokens.as_slice() else {
        return Err("invalid original CommandMarkerImage".into());
    };
    Ok((!name.eq_ignore_ascii_case("None")).then(|| name.clone()))
}

fn picture(declaration: &Declaration) -> Result<Picture, Box<dyn Error>> {
    let lines = &declaration.lines;
    let coords = field(lines, 0, "Coords")?;
    let rect = Rect::from_corners(
        Vec2::new(coord(coords, "Left")?, coord(coords, "Top")?),
        Vec2::new(coord(coords, "Right")?, coord(coords, "Bottom")?),
    );
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Err("empty mapped image".into());
    }
    let declared_size = Vec2::new(
        value(lines, 0, "TextureWidth")?.parse()?,
        value(lines, 0, "TextureHeight")?.parse()?,
    );
    // Image::parseImageCoords leaves an axis unnormalized when its declared size is zero.
    let divisor = Vec2::new(
        if declared_size.x == 0.0 {
            1.0
        } else {
            declared_size.x
        },
        if declared_size.y == 0.0 {
            1.0
        } else {
            declared_size.y
        },
    );
    Ok(Picture {
        texture: value(lines, 0, "Texture")?.to_ascii_lowercase(),
        rect,
        // Image::parseImageCoords normalizes against the INI dimensions, not the loaded DDS.
        uv: Rect::from_corners(rect.min / divisor, rect.max / divisor),
        status: value(lines, 0, "Status")?.into(),
    })
}

fn window_rects(bytes: &[u8]) -> Result<BTreeMap<String, Rect>, Box<dyn Error>> {
    let text = std::str::from_utf8(bytes)?;
    let mut windows = BTreeMap::new();
    for block in text.split("WINDOWTYPE = ").skip(1) {
        let name = block
            .split_once("NAME = \"")
            .and_then(|(_, value)| value.split_once('"'))
            .map(|(name, _)| name)
            .ok_or("WND window has no name")?;
        windows.insert(name.to_owned(), window_area(block)?);
    }
    Ok(windows)
}

fn window_area(block: &str) -> Result<Rect, Box<dyn Error>> {
    let coords = block
        .split_once("SCREENRECT = ")
        .and_then(|(_, value)| value.split_once(';'))
        .map(|(coords, _)| coords)
        .ok_or("WND window has no rectangle")?;
    let numbers: Vec<u16> = coords
        .split(|character: char| !character.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    let [x1, y1, x2, y2, width, height] = numbers.as_slice() else {
        return Err("unsupported WND creation resolution".into());
    };
    if Vec2::new(f32::from(*width), f32::from(*height))
        != Vec2::new(UI_DESIGN_WIDTH, UI_DESIGN_HEIGHT)
    {
        return Err("unsupported WND creation resolution".into());
    }
    Ok(Rect::from_corners(
        Vec2::new(f32::from(*x1), f32::from(*y1)),
        Vec2::new(f32::from(*x2), f32::from(*y2)),
    ))
}

fn translate(strings: &BTreeMap<String, String>, key: &str) -> Result<String, Box<dyn Error>> {
    strings
        .get(&key.to_ascii_lowercase())
        .map(|value| value.replace('&', ""))
        .ok_or_else(|| format!("missing original UI text {key}").into())
}

fn menu_images() -> impl Iterator<Item = &'static str> {
    [
        "Active-Unchecked",
        "Active-Checked",
        "Active-HiLighted",
        "Disabled-Unchecked",
        "Disabled-Checked",
        "hilightedbox",
        "dehilightedbox",
        "linebox",
        "Helpbox-top",
        "Helpbox-middle",
        "Helpbox-bottom",
        "arrow",
        "ExperienceBar",
        "Cameo_hilited",
        "Cameo_push",
        "SSChevron1L",
        "SSChevron2L",
        "SSChevron3L",
        "MainMenuBackdrop",
        "MainMenuRuler",
        "GeneralsLogo",
        "PowerPointG",
        "PowerPointY",
        "PowerPointR",
        "PowerBarSlider",
        "TextEntryEnabledLeftEnd",
        "TextEntryEnabledRightEnd",
        "TextEntryEnabledRepeatingCenter",
        "TextEntryEnabledSmallRepeatingCenter",
        "TextEntryHiliteLeftEnd",
        "TextEntryHiliteRightEnd",
        "TextEntryHiliteRepeatingCenter",
        "TextEntryHiliteSmallRepeatingCenter",
        "VSliderDownButtonEnabled",
        "VSliderDownButtonHilite",
        "VSliderDownButtonHiliteSelected",
        "VSliderDownButtonDisabled",
        "TextEntryDisabledLeftEnd",
        "TextEntryDisabledRightEnd",
        "TextEntryDisabledRepeatingCenter",
        "TextEntryDisabledSmallRepeatingCenter",
        "Cash",
        "TecBuilding",
        "ScrollBarThumbEnabled",
        "ScrollBarThumbDisabled",
        "ScrollBarThumbHilite",
        "ScrollBarThumbHiliteSelected",
        "BlackSquare",
        "PlayerStart",
        "PlayerStartDisabled",
        "VSliderUpButtonEnabled",
        "VSliderUpButtonHilite",
        "VSliderUpButtonHiliteSelected",
        "VSliderUpButtonDisabled",
        "RadioButtonEnabledLeft",
        "RadioButtonEnabledMiddle",
        "RadioButtonEnabledRight",
        "RadioButtonHilightedLeft",
        "RadioButtonHilightedMiddle",
        "RadioButtonHilightedRight",
        "PlayerStartHilite",
        "PlayerStartHilitePushed",
        "ListBoxHiliteItemLeftEnd",
        "ListBoxHiliteItemRightEnd",
        "ListBoxHiliteItemRepeatingCenter",
        "ListBoxHiliteItemSmallRepeatingCenter",
        "ListBoxHiliteSelectedItemLeftEnd",
        "ListBoxHiliteSelectedItemRightEnd",
        "ListBoxHiliteSelectedItemRepeatingCenter",
        "ListBoxHiliteSelectedItemSmallRepeatingCenter",
    ]
    .into_iter()
}

const MENU_WINDOW_FILES: &[&str] = &[
    "window/controlbar.wnd",
    "window/generalsexppoints.wnd",
    "window/controlbarpopupdescription.wnd",
    "window/menus/mainmenu.wnd",
    "window/menus/saveload.wnd",
    "window/menus/popupsaveload.wnd",
    "window/menus/popupreplay.wnd",
    "window/menus/replaymenu.wnd",
    "window/menus/creditsmenu.wnd",
    "window/menus/skirmishgameoptionsmenu.wnd",
    "window/menus/skirmishmapselectmenu.wnd",
    "window/menus/quitmenu.wnd",
    "window/menus/quitnosave.wnd",
    "window/menus/messagebox.wnd",
    "window/menus/quitmessagebox.wnd",
];

fn menu_windows(assets: &VirtualAssets) -> Result<BTreeMap<String, Rect>, Box<dyn Error>> {
    let mut windows = BTreeMap::new();
    for path in MENU_WINDOW_FILES {
        windows.extend(
            window_rects(&assets.read(path)?.bytes).map_err(|error| format!("{path}: {error}"))?,
        );
    }
    Ok(windows)
}

fn starting_money(file: &ContentFile) -> Result<(Vec<u32>, u32), Box<dyn Error>> {
    // MultiplayerSettings::addStartingMoneyChoice keeps declaration order.
    let mut choices = Vec::new();
    let mut default = 0;
    for choice in file
        .declarations
        .iter()
        .filter(|item| item.kind == "MultiplayerStartingMoneyChoice")
    {
        let amount = value(&choice.lines, 0, "Value")?.parse()?;
        choices.push(amount);
        if optional_value(&choice.lines, "Default")?
            .is_some_and(|value| value.eq_ignore_ascii_case("Yes"))
        {
            default = amount;
        }
    }
    Ok((choices, default))
}

fn color_labels(
    assets: &VirtualAssets,
    labels: &BTreeMap<String, String>,
) -> Result<Vec<String>, Box<dyn Error>> {
    let file = content::scan(assets.read("data/ini/multiplayer.ini")?)?;
    file.declarations
        .iter()
        .filter(|item| item.kind == "MultiplayerColor")
        .map(|item| translate(labels, value(&item.lines, 0, "TooltipName")?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{coord, strings};

    #[test]
    fn original_tree_display_name_consumes_one_label_and_keeps_missing_default() {
        let file = super::content::scan(generals_assets::virtual_assets::Asset {
            path: "NatureProp.ini".into(),
            origin: "ThingTemplate DisplayName parsing".into(),
            bytes: b"Object GenericTree\nDisplayName=OBJECT:DogwoodTree OPTIMIZED_TREE\nEnd\nObject Unnamed\nEnd\nObject Invalid\nDisplayName=\nEnd\n".to_vec(),
        }).unwrap();
        let labels = std::collections::BTreeMap::from([(
            "object:dogwoodtree".to_owned(),
            "Dogwood tree".to_owned(),
        )]);
        assert_eq!(
            super::object_display_name(&file.declarations[0].lines, &labels).unwrap(),
            "Dogwood tree"
        );
        assert!(
            super::object_display_name(&file.declarations[1].lines, &labels)
                .unwrap()
                .is_empty()
        );
        assert!(super::object_display_name(&file.declarations[2].lines, &labels).is_err());
    }

    #[test]
    fn object_art_uses_the_last_authored_portrait_and_button_assignments() {
        let file = super::content::scan(generals_assets::virtual_assets::Asset {
            path: "FactionBuilding.ini".into(),
            origin: "Repeated original ThingTemplate art fields".into(),
            bytes: b"Object Launcher\nSelectPortrait=FirstPortrait\nButtonImage=FirstIcon\nSelectPortrait=FinalPortrait\nButtonImage=FinalIcon\nEnd\n".to_vec(),
        }).unwrap();
        assert_eq!(
            super::object_art(&file.declarations[0].lines).unwrap(),
            ["FinalPortrait", "FinalIcon"]
        );
    }

    #[test]
    fn starting_money_preserves_authored_order_and_default() {
        let file = super::content::scan(generals_assets::virtual_assets::Asset {
            path: "multiplayer.ini".into(),
            origin: "source money choices".into(),
            bytes: b"MultiplayerStartingMoneyChoice\nValue=5000\nEnd\nMultiplayerStartingMoneyChoice\nValue=10000\nDefault=Yes\nEnd\nMultiplayerStartingMoneyChoice\nValue=20000\nEnd\n".to_vec(),
        }).unwrap();
        assert_eq!(
            super::starting_money(&file).unwrap(),
            (vec![5000, 10000, 20000], 10000)
        );
    }

    #[test]
    fn inventory_marker_reads_faction_scheme_and_retains_native_null_default() {
        for marker in ["SAEmptyFrame", "SNEmptyFrame", "SUEmptyFrame", "None", ""] {
            let field = if marker.is_empty() {
                String::new()
            } else {
                format!("CommandMarkerImage {marker}\n")
            };
            let file = super::content::scan(generals_assets::virtual_assets::Asset {
                path: "ControlBarScheme.ini".into(),
                origin: "Original inventory marker initialization".into(),
                bytes: format!("ControlBarScheme Fixture\n{field}End\n").into_bytes(),
            })
            .unwrap();
            assert_eq!(
                super::command_marker(&file.declarations[0].lines)
                    .unwrap()
                    .as_deref(),
                (!marker.is_empty() && marker != "None").then_some(marker)
            );
        }
    }

    #[test]
    fn command_upgrade_requirement_retains_player_versus_object_scope() {
        for (scope, type_line) in [
            ("PLAYER", "Type = PLAYER"),
            ("OBJECT", "Type = OBJECT"),
            ("PLAYER", ""),
        ] {
            let bytes = format!(
                "CommandButton Mode\n Options = CHECK_LIKE NEED_UPGRADE\n Upgrade = Research\nEnd\nUpgrade Research\n {type_line}\nEnd\n"
            ).into_bytes();
            let file = super::content::scan(generals_assets::virtual_assets::Asset {
                path: "CommandButton.ini".into(),
                origin: "Original NEED_UPGRADE scope fixture".into(),
                bytes,
            })
            .unwrap();
            let upgrade = super::required_upgrade(&file.declarations[0], &file)
                .unwrap()
                .unwrap();
            match upgrade {
                super::RequiredUpgrade::Player(name) => {
                    assert_eq!(scope, "PLAYER");
                    assert_eq!(name, "Research");
                }
                super::RequiredUpgrade::Object(name) => {
                    assert_eq!(scope, "OBJECT");
                    assert_eq!(name, "Research");
                }
            }
        }
    }

    #[test]
    fn coordinate_accepts_source_whitespace_and_rejects_missing_value() {
        let tokens = ["Left:85", "Top:", "424", "Right:109", "Bottom:", "446"].map(str::to_owned);
        assert!((coord(&tokens, "Top").expect("source coordinate") - 424.0).abs() < f32::EPSILON);
        assert!(coord(&["Top:".into(), "Right:109".into()], "Top").is_err());
    }

    #[test]
    fn csf_decodes_unicode_and_uses_first_variant() {
        let mut bytes = b" FSC".to_vec();
        for value in [3_u32, 1, 2, 0, 0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(b" LBL");
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.push(b'x');
        bytes.extend(b" RTS");
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend([0xbe, 0xff, 0x56, 0xfc]);
        bytes.extend(b" RTS");
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([0xbd, 0xff]);
        assert_eq!(strings(&bytes).expect("valid CSF")["x"], "AΩ");
        bytes.pop();
        assert!(strings(&bytes).is_err());
    }

    #[test]
    fn csf_rejects_truncated_declared_payload_without_allocating_it() {
        let mut bytes = b" FSC".to_vec();
        for value in [3_u32, 1, 1, 0, 0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(b" LBL");
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.push(b'x');
        bytes.extend(b" RTS");
        bytes.extend(u32::MAX.to_le_bytes());
        assert!(strings(&bytes).is_err());
    }
    #[test]
    fn strategy_command_options_select_exactly_one_original_plan() {
        use generals_sim::skirmish::battle_plan::Plan;
        for (option, expected) in [
            ("OPTION_ONE", Some(Plan::Bombardment)),
            ("OPTION_TWO", Some(Plan::HoldTheLine)),
            ("OPTION_THREE", Some(Plan::SearchAndDestroy)),
            ("OPTION_ONE OPTION_TWO", None),
            ("", None),
        ] {
            let file = super::content::scan(generals_assets::virtual_assets::Asset {
                path: "CommandButton.ini".into(), origin: "source strategy command fixture".into(),
                bytes: format!("CommandButton Plan\nCommand=SPECIAL_POWER\nSpecialPower=SpecialAbilityChangeBattlePlans\nOptions=NEED_SPECIAL_POWER_SCIENCE CHECK_LIKE {option}\nEnd\n").into_bytes(),
            }).unwrap();
            assert_eq!(
                super::promotions::special_power(&file.declarations[0].lines).unwrap(),
                Some("SpecialAbilityChangeBattlePlans")
            );
            assert!(super::battle_plan_option(&file.declarations[0]).ok() == expected);
        }
    }
}

//! `OptionsMenu` detail, MSAA and advanced display controls.
use super::{Editor, Menu, UiData};
use crate::{
    playtest_ui::{self, Layer, menu, window_geometry::WindowRect},
    settings::options_preferences::Preferences,
};
use bevy::prelude::*;
use std::collections::BTreeMap;
mod controls;
mod input;
pub use controls::{present, update};

const LEVELS: [&str; 5] = ["Low", "Medium", "High", "VeryHigh", "Custom"];
const SWITCHES: [(&str, &str, bool); 10] = [
    ("Check3DShadows", "UseShadowVolumes", true),
    ("Check2DShadows", "UseShadowDecals", true),
    ("CheckCloudShadows", "UseCloudMap", true),
    ("CheckGroundLighting", "UseLightMap", true),
    ("CheckSmoothWater", "ShowSoftWaterEdge", true),
    ("CheckExtraAnimations", "ExtraAnimations", true),
    ("CheckNoDynamicLOD", "DynamicLOD", true),
    ("CheckHeatEffects", "HeatEffects", true),
    ("CheckBehindBuilding", "BuildingOcclusion", true),
    ("CheckShowProps", "ShowTrees", true),
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Combo {
    Detail,
    Antialias,
    Resolution,
}
impl Combo {
    const fn name(self) -> &'static str {
        match self {
            Self::Detail => "ComboBoxDetail",
            Self::Antialias => "ComboBoxAntiAliasing",
            Self::Resolution => "ComboBoxResolution",
        }
    }
    const fn index(self) -> usize {
        match self {
            Self::Detail => 0,
            Self::Antialias => 1,
            Self::Resolution => 2,
        }
    }
}
#[derive(Clone, Copy)]
pub enum Action {
    Open(Combo),
    Choose(Combo, usize),
    Toggle(usize),
    ToggleFps,
    Scroll(isize),
    Close,
    Keep,
    Back,
}

#[derive(Default)]
pub(super) struct Edit {
    list: List,
    render: Render,
    level: usize,
    initial: usize,
    msaa: usize,
    switches: [bool; 10],
    advanced: bool,
    enabled: bool,
    shown: [bool; 3],
    texture: i32,
    particles: i32,
    fps_limit: bool,
    focused: Option<Slider>,
    slider_press: Option<SliderPress>,
    mode_labels: Vec<String>,
    mode_selected: usize,
    max_display: [usize; 3],
}
#[derive(Default)]
struct List {
    open: Option<Combo>,
    cursor: usize,
    first: usize,
    native_focus: bool,
    position: Option<f32>,
    thumb_position: Option<f32>,
    drag: Option<f32>,
    geometry: Option<(Rect, f32)>,
    count: usize,
}
impl List {
    fn position(&self, height: f32) -> f32 {
        self.position.unwrap_or_else(|| {
            if self.first == 0 {
                0.0
            } else {
                let offset =
                    f32::from(u16::try_from(self.first).expect("native list count")) * height;
                offset + 1.0
            }
        })
    }
    fn maximum(&self) -> f32 {
        let Some((area, height)) = self.geometry else {
            return 0.0;
        };
        let count = self.count;
        {
            let total = f32::from(u16::try_from(count).expect("native list count")) * height;
            (total - area.height() + 3.0).max(0.0)
        }
    }
    fn scroll_to(&mut self, raw: f32) {
        let Some((_, height)) = self.geometry else {
            return;
        };
        let maximum = self.maximum();
        let raw = raw.clamp(0.0, maximum);
        let position = raw.min((maximum - 2.0).max(0.0));
        self.thumb_position = Some(raw);
        self.position = Some(position);
        self.first = num_traits::ToPrimitive::to_usize(&(position / height).floor())
            .expect("native bounded list scroll");
    }
}

#[derive(Default)]
struct Render {
    dirty: bool,
    active: bool,
    viewport: Option<(UVec2, u32)>,
}

impl Editor {
    pub(crate) fn invalidate_graphics_controls(&mut self) {
        self.graphics.render = Render::default();
    }
}

impl Edit {
    pub(super) fn load(
        &mut self,
        prefs: &Preferences,
        lod: Option<&crate::settings::graphics_settings::GameLod>,
        enabled: bool,
        data: &UiData,
    ) {
        self.max_display = [Combo::Detail, Combo::Antialias, Combo::Resolution]
            .map(|combo| data.options.graphics.max_display[combo.name()]);
        let level = prefs
            .field("StaticGameLOD")
            .or_else(|| prefs.field("IdealStaticGameLOD"));
        self.level = LEVELS
            .iter()
            .position(|option| level.is_some_and(|s| s.eq_ignore_ascii_case(option)))
            .unwrap_or(2);
        if let Some(lod) = lod {
            self.level = lod.level;
        }
        self.initial = self.level;
        self.enabled = enabled;
        self.msaa = match prefs
            .field("AntiAliasing")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0)
        {
            0 | 1 => 0,
            2 | 3 => 1,
            4..=7 => 2,
            _ => 3,
        };
        self.switches = SWITCHES.map(|(_, key, default)| {
            prefs
                .field(key)
                .map_or(default, |s| s.eq_ignore_ascii_case("yes"))
        });
        self.texture = prefs
            .field("TextureReduction")
            .and_then(|value| value.parse::<i32>().ok())
            .map_or(2, |value| 2 - value);
        self.particles = prefs
            .field("MaxParticleCount")
            .and_then(|value| value.parse().ok())
            .unwrap_or(5000);
        self.fps_limit = prefs.render_limit_enabled(true);
        if let Some(lod) = lod {
            self.switches = lod.switches;
            self.texture = 2 - i32::from(lod.texture_reduction);
            self.particles = i32::try_from(lod.max_particles).expect("native particle count");
            self.fps_limit = lod.fps_limit;
        }
        self.list.open = None;
        self.shown = [Combo::Detail, Combo::Antialias, Combo::Resolution]
            .map(|combo| !data.options.graphics.hidden_combos.contains(combo.name()));
        self.advanced = false;
        self.render.dirty = true;
        self.focused = None;
        self.cancel_drag();
        self.render.viewport = None;
    }
    const fn count(&self, combo: Combo) -> usize {
        match combo {
            Combo::Detail => 5,
            Combo::Antialias => 4,
            Combo::Resolution => self.mode_labels.len(),
        }
    }
    fn visible(&self, combo: Combo) -> usize {
        self.count(combo)
            .min(self.max_display[combo.index()])
            .max(1)
    }
    pub(super) fn set_modes(&mut self, modes: &[[u32; 2]], current: [u32; 2]) {
        self.mode_labels = modes
            .iter()
            .map(|[width, height]| format!("{width} x {height}"))
            .collect();
        self.mode_selected = modes
            .iter()
            .position(|&mode| mode == current)
            .expect("active mode appended to native combo");
        self.render.dirty = true;
    }
    pub(super) const fn selected_mode(&self) -> usize {
        self.mode_selected
    }
    pub(super) fn resolution_choice(&self, action: Action) -> Option<usize> {
        match action {
            Action::Choose(Combo::Resolution, row)
                if self.list.open == Some(Combo::Resolution) && row < self.mode_labels.len() =>
            {
                Some(row)
            }
            _ => None,
        }
    }
    pub(super) const fn close_list(&mut self) {
        self.list.open = None;
        self.render.dirty = true;
    }
    pub(super) fn fields(&self) -> BTreeMap<&'static str, String> {
        let mut fields = BTreeMap::from([
            ("StaticGameLOD", LEVELS[self.level].to_owned()),
            ("AntiAliasing", [0, 2, 4, 8][self.msaa].to_string()),
        ]);
        if self.level == 4 {
            fields.insert("TextureReduction", (2 - self.texture).to_string());
            fields.insert("MaxParticleCount", self.particles.to_string());
            // OptionsMenu.cpp: Never write this out; UnlockFPS is not applied or persisted.
            for ((_, key, _), checked) in SWITCHES.iter().zip(self.switches) {
                fields.insert(key, if checked { "yes" } else { "no" }.to_owned());
            }
        }
        fields
    }
    pub(super) fn activate(&mut self, action: Action) {
        match action {
            Action::Open(combo)
                if self.shown[combo.index()]
                    && !self.advanced
                    && (combo == Combo::Antialias || self.enabled) =>
            {
                self.list.open = if self.list.open == Some(combo) {
                    None
                } else {
                    Some(combo)
                };
                self.list.cursor = match combo {
                    Combo::Detail => self.level,
                    Combo::Antialias => self.msaa,
                    Combo::Resolution => self.mode_selected,
                };
                self.list.count = self.count(combo);
                self.list.first = self.list.cursor.saturating_sub(self.visible(combo) - 1);
                self.list.native_focus = false;
                self.list.position = None;
                self.list.thumb_position = None;
                self.list.drag = None;
            }
            Action::Choose(combo, row)
                if self.list.open == Some(combo) && row < self.count(combo) =>
            {
                self.list.open = None;
                match combo {
                    Combo::Detail => {
                        self.level = row;
                        self.advanced = row == 4;
                    }
                    Combo::Antialias => self.msaa = row,
                    Combo::Resolution => self.mode_selected = row,
                }
            }
            Action::Toggle(i) if self.advanced && i < SWITCHES.len() => {
                self.switches[i] = !self.switches[i];
            }
            Action::ToggleFps if self.advanced => self.fps_limit = !self.fps_limit,
            Action::Scroll(delta) if self.list.open.is_some() => {
                let combo = self.list.open.expect("open combo");
                if let Some((area, height)) = self.list.geometry {
                    if delta < 0 {
                        self.list.first = self.list.first.saturating_sub(1);
                    } else if self.list.position(height) + area.height()
                        <= f32::from(u16::try_from(self.count(combo)).expect("native list count"))
                            * height
                    {
                        self.list.first = (self.list.first + 1).min(self.count(combo) - 1);
                    }
                    self.list.position = None;
                    self.list.thumb_position = None;
                }
            }
            Action::Close => self.list.open = None,
            Action::Keep if self.advanced => self.advanced = false,
            Action::Back if self.advanced => {
                self.level = self.initial;
                self.advanced = false;
            }
            _ => {}
        }
        self.render.dirty = true;
    }
    pub(super) const fn advanced(&self) -> bool {
        self.advanced
    }
}

enum SliderPress {
    Texture,
    ParticleThumb(f32),
    ParticleTrack,
}

#[derive(Clone, Copy)]
enum Slider {
    Texture,
    Particles,
}
impl Slider {
    const ALL: [Self; 2] = [Self::Texture, Self::Particles];
    const fn name(self) -> &'static str {
        match self {
            Self::Texture => "LowResSlider",
            Self::Particles => "ParticleCapSlider",
        }
    }
    fn bounds(self, data: &UiData) -> [i32; 2] {
        data.options.graphics.sliders[self.name()]
    }
    fn layout(self, data: &UiData, window: &Window, edit: &Edit) -> (Rect, super::slider::Boxes) {
        let render = window.physical_size().as_vec2();
        let area =
            playtest_ui::window_geometry::render_rect(data.options.area(self.name()), render);
        let cells = super::slider::boxes(
            area,
            render.x / playtest_ui::UI_DESIGN_WIDTH,
            data.image_size("hilightedbox").x,
            self.value(edit),
            self.bounds(data),
        );
        (area, cells)
    }
    const fn value(self, edit: &Edit) -> i32 {
        match self {
            Self::Texture => edit.texture,
            Self::Particles => edit.particles,
        }
    }
    const fn set(self, edit: &mut Edit, value: i32) {
        if self.value(edit) == value {
            return;
        }
        match self {
            Self::Texture => edit.texture = value,
            Self::Particles => edit.particles = value,
        }
        edit.render.dirty = true;
    }
}
fn label(data: &UiData, edit: &Edit, combo: Combo, row: usize) -> String {
    let key = match combo {
        Combo::Detail => format!("GUI:{}", LEVELS[row]),
        Combo::Antialias => format!("GUI:AntiAliasing{row}"),
        Combo::Resolution => return edit.mode_labels[row].clone(),
    };
    if combo == Combo::Detail && row == 3 && !data.labels.contains_key(&key.to_ascii_lowercase()) {
        return "Very High".into();
    }
    crate::control_bar::tooltips::fetch(&data.labels, &key)
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;
    use crate::settings::options_preferences::Preferences;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/options/graphics/installed.rs"
    ));
}

#[cfg(test)]
mod list_tests {
    use super::*;

    #[test]
    fn native_slider_scalar_clips_display_two_pixels_before_thumb_and_keeps_programmatic_top() {
        // Five15px text cells advance16px; Combo MAXDISPLAY4 reserves72px.
        let mut list = List {
            open: Some(Combo::Detail),
            count: 5,
            geometry: Some((Rect::new(100.0, 200.0, 300.0, 272.0), 16.0)),
            ..Default::default()
        };
        assert_eq!(list.maximum().to_bits(), 11.0_f32.to_bits());
        list.scroll_to(11.0);
        assert_eq!(list.position(16.0).to_bits(), 9.0_f32.to_bits());
        assert_eq!(list.thumb_position.unwrap().to_bits(), 11.0_f32.to_bits());
        assert_eq!(list.first, 0);
        // adjustDisplay(updateSlider=TRUE) keeps native row+1 overscroll;
        // only the scrollbar child clamps, not the programmed display position.
        list.position = None;
        list.first = 1;
        assert_eq!(list.position(16.0).to_bits(), 17.0_f32.to_bits());
        list.first = 4;
        assert_eq!(list.position(16.0).to_bits(), 65.0_f32.to_bits());
    }
}

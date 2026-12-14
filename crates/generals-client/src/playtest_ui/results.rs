//! `ScriptActions` result banner followed by the original skirmish `ScoreScreen`.
mod advice;
pub mod saved;
#[cfg(test)]
mod tests;
use super::{Action, FontPoints, Layer, Menu, UiData, at, faction_index, menu};
use crate::{
    control_bar::results::{COLUMNS, Window},
    playtest::Match,
};
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum ResultAction {
    Victory,
    Defeat,
    LocalDefeat,
}

#[derive(Resource)]
pub struct ResultsScreen {
    generation: u32,
    recorded: Option<u32>,
    advice: Option<String>,
    pub elapsed: Option<u32>,
    message: Option<ResultAction>,
    local_defeat_shown: bool,
    close_at: Option<u64>,
    pub rows: Vec<usize>,
}

impl ResultsScreen {
    pub const fn local_defeat(&self) -> bool {
        matches!(self.message, Some(ResultAction::LocalDefeat)) && !self.scores()
    }

    pub const fn observer_quit(&self) -> bool {
        self.local_defeat_shown
            && matches!(
                self.message,
                Some(ResultAction::Victory | ResultAction::Defeat)
            )
            && matches!(self.elapsed, Some(0..120))
    }

    pub fn apply(&mut self, action: ResultAction, battle: &mut Match, menu: &mut Menu) {
        if battle.observing_from_start() {
            if matches!(action, ResultAction::LocalDefeat) {
                return;
            }
            self.local_defeat_shown = true;
        }
        self.show(action, battle.simulation.tick);
        menu.clear_confirmation();
        battle.paused = false;
        battle.promotions_open = false;
        match action {
            ResultAction::LocalDefeat => {}
            ResultAction::Victory | ResultAction::Defeat => {
                battle.simulation.start_end_game_timer();
                battle.clear_drawable_selection();
                self.enter(battle, 0);
            }
        }
        eprintln!(
            "Result action: generation={} frame={} action={action:?} observer_quit={} outcome={:?} ended={:?} score_deadline={:?}",
            battle.generation,
            battle.simulation.tick,
            self.observer_quit(),
            battle.simulation.outcome,
            battle.simulation.ended_at,
            battle.simulation.end_game_at,
        );
    }

    const fn show(&mut self, action: ResultAction, frame: u64) {
        self.message = Some(action);
        if matches!(action, ResultAction::LocalDefeat) {
            self.local_defeat_shown = true;
            self.close_at = Some(frame + 120);
        }
    }

    fn close_expired(&mut self, frame: u64) {
        if self.close_at.is_some_and(|deadline| frame >= deadline) {
            self.close_at = None;
            self.message = None;
        }
    }

    pub const fn scores(&self) -> bool {
        matches!(self.elapsed, Some(120..))
    }

    pub const fn banner(&self, victorious: bool) -> bool {
        !self.local_defeat_shown
            && matches!(self.elapsed, Some(0..120))
            && matches!(
                (self.message, victorious),
                (Some(ResultAction::Victory), true) | (Some(ResultAction::Defeat), false)
            )
    }

    pub fn enter(&mut self, battle: &mut Match, elapsed: u32) {
        if elapsed == 120 && !self.scores() {
            eprintln!(
                "Score screen opened: generation={} frame={} winning_player={:?} defeated={:?}",
                battle.generation,
                battle.simulation.tick,
                battle.simulation.outcome,
                battle.simulation.defeated,
            );
        }
        self.generation = battle.generation;
        self.elapsed = Some(elapsed);
        self.refresh_rows(battle);
        battle.paused = elapsed == 120;
        battle.promotions_open = false;
        battle.placing = None;
    }

    pub(crate) fn refresh_rows(&mut self, battle: &Match) {
        self.rows = score_order(
            (0..battle.simulation.slots.len())
                .filter(|&owner| battle.simulation.occupied[owner])
                .map(|owner| {
                    (
                        owner,
                        battle.simulation.players[owner]
                            .statistics
                            .calculate_score(),
                    )
                }),
        );
    }
}

fn score_order(rows: impl IntoIterator<Item = (usize, u32)>) -> Vec<usize> {
    // ScoreScreen::grabMultiPlayerInfo uses signed Int keys, one shared adder,
    // and one collision check. Assignment may replace a previous adjusted key.
    let mut scores = std::collections::BTreeMap::new();
    let mut adder = 1_i32;
    for (owner, score) in rows {
        let mut score = score.cast_signed();
        if scores.contains_key(&score) {
            score = score.wrapping_add(adder);
            adder = adder.wrapping_add(1);
        }
        scores.insert(score, owner);
    }
    scores.into_values().rev().collect()
}

#[derive(Component)]
pub struct Cell {
    pub row: usize,
    pub column: Option<usize>,
}

#[derive(Component)]
pub struct Label;

#[derive(Component)]
pub struct SideIcon(usize);

pub fn tick(mut screen: ResMut<ResultsScreen>, mut battle: ResMut<Match>) {
    if screen.generation != battle.generation || !battle.started {
        screen.generation = battle.generation;
        screen.elapsed = None;
        screen.message = None;
        screen.local_defeat_shown = false;
        screen.close_at = None;
    }
    if !battle.started || battle.paused {
        return;
    }
    let frame = battle.simulation.tick;
    screen.close_expired(frame);
    let Some(deadline) = battle.simulation.end_game_at else {
        return;
    };
    let elapsed = u32::try_from(frame.saturating_sub(deadline - 120))
        .unwrap_or(120)
        .min(120);
    screen.enter(&mut battle, elapsed);
}

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    commands.insert_resource(ResultsScreen {
        generation: u32::MAX,
        recorded: None,
        advice: None,
        elapsed: None,
        message: None,
        local_defeat_shown: false,
        close_at: None,
        rows: vec![0, 1],
    });
    for (name, victorious) in [
        ("Victorious.wnd:", true),
        ("Victorious.wnd:Victorious", true),
        ("Defeat.wnd:Defeat", false),
        ("Defeat.wnd:DefeatImage", false),
    ] {
        window(commands, data, name, Layer::ResultBanner(victorious), 60);
    }
    for name in ["LocalDefeat.wnd:", "LocalDefeat.wnd:Defeat"] {
        window(commands, data, name, Layer::LocalDefeat, 60);
    }
    for name in ["ObserverQuit.wnd:Defeat", "ObserverQuit.wnd:DefeatImage"] {
        window(commands, data, name, Layer::ObserverQuit, 60);
    }
    // Native window traversal draws the parent artwork before its backing child.
    // Separate roots must not depend on ECS archetype or recycled-entity order.
    for (name, order) in [("ParentScoreScreen", 60), ("MainBackdrop", 61), ("", 62)] {
        window(
            commands,
            data,
            &format!("ScoreScreen.wnd:{name}"),
            Layer::Results,
            order,
        );
    }
    label(commands, data, "StaticTextPlayerName", None);
    for (index, (header, column, icon)) in COLUMNS.iter().enumerate() {
        label(commands, data, &format!("StaticText{header}"), None);
        window(
            commands,
            data,
            &format!("ScoreScreen.wnd:Cameo{icon}"),
            Layer::Results,
            62,
        );
        for row in 0..8 {
            label(
                commands,
                data,
                &format!("StaticText{column}{row}"),
                Some(Cell {
                    row,
                    column: Some(index),
                }),
            );
        }
    }
    for row in 0..8 {
        label(
            commands,
            data,
            &format!("StaticTextPlayer{row}"),
            Some(Cell { row, column: None }),
        );
        let area = data.results.windows[&format!("ScoreScreen.wnd:GameWindowWinner{row}")].area;
        commands.spawn((
            Layer::Results,
            SideIcon(row),
            data.image(&data.results.side_icons[0]),
            super::window_geometry::WindowRect(area),
            at(area),
            ZIndex(62),
        ));
    }
    advice::setup(commands, data);
    super::library::replay_save::setup(commands, data);
    let button = &data.results.windows["ScoreScreen.wnd:ButtonOk"];
    let entity = menu::button_at_size(
        commands,
        data,
        Action::ConfirmMenu,
        Layer::Results,
        button.area,
        &button.text,
        data.window_fonts.window("ScoreScreen.wnd:ButtonOk"),
    );
    super::library::caption::attach(commands, entity, button.text_states);
}

fn window(commands: &mut Commands, data: &UiData, name: &str, layer: Layer, order: i32) {
    let window = &data.results.windows[name];
    if !window.draws {
        return;
    }
    let mut entity = commands.spawn((
        layer,
        super::window_geometry::WindowRect(window.area),
        at(window.area),
        ZIndex(order),
    ));
    if let Some(image) = &window.image {
        entity.insert(data.image(image));
    } else {
        entity.insert((
            super::window_geometry::WindowBorder,
            Node {
                border: UiRect::all(px(1)),
                ..at(window.area)
            },
            BackgroundColor(window.background),
            BorderColor::all(window.border),
        ));
    }
}

fn label(commands: &mut Commands, data: &UiData, name: &str, cell: Option<Cell>) -> Entity {
    let source: &Window = &data.results.windows[&format!("ScoreScreen.wnd:{name}")];
    let mut area = source.area;
    if let Some(Cell { row, column: None }) = &cell {
        // The score WND overlaps the name window and the faction icon. Start
        // its text margin at the icon edge while keeping the authored right edge.
        let icon = &data.results.windows[&format!("ScoreScreen.wnd:GameWindowWinner{row}")];
        area.min.x = area.min.x.max(icon.area.max.x).min(area.max.x);
    }
    let font = data.window_fonts.window(&format!("ScoreScreen.wnd:{name}"));
    let mut entity = commands.spawn((
        Layer::Results,
        super::window_geometry::WindowRect(area),
        ZIndex(63),
        Label,
        super::static_text::StaticTextEnabled(
            font.static_draw.is_none_or(|draw| draw.initially_enabled),
        ),
        Text::new(&source.text),
        TextFont {
            font_size: FontSize::Px(source.font_size),
            ..default()
        },
        FontPoints(source.font_size),
        font,
        TextColor(source.text_color),
        TextShadow {
            offset: Vec2::ONE,
            color: source.text_border,
        },
        TextLayout::default(),
        at(area),
    ));
    if let Some(cell) = cell {
        entity.insert(cell);
    }
    entity.id()
}

type AdviceView<'w, 's> = (
    Query<
        'w,
        's,
        (
            &'static mut Text,
            &'static mut Node,
            &'static mut TextShadow,
        ),
        (With<advice::Advice>, Without<Cell>),
    >,
    Query<'w, 's, &'static mut Visibility, With<advice::Panel>>,
);

pub fn update(
    mut screen: ResMut<ResultsScreen>,
    battle: Res<Match>,
    mut data: ResMut<UiData>,
    mut fields: Query<(&Cell, &mut Text, &mut TextColor), Without<advice::Advice>>,
    mut icons: Query<(&SideIcon, &mut ImageNode, &mut Node), Without<advice::Advice>>,
    advice_view: AdviceView<'_, '_>,
    resources: (
        Res<crate::settings::options_preferences::Preferences>,
        ResMut<crate::model_animation::Animations>,
        Single<&bevy::window::Window, With<bevy::window::PrimaryWindow>>,
    ),
) {
    let battle = battle.into_inner();
    let data = &mut *data;
    let (mut advice_text, mut advice_panels) = advice_view;
    for mut panel in &mut advice_panels {
        panel.set_if_neq(Visibility::Hidden);
    }
    let (preferences, mut animations, window) = resources;
    if !battle.started || !screen.scores() {
        return;
    }
    if screen.recorded != Some(battle.generation) {
        screen.recorded = Some(battle.generation);
        advice::populate(
            &mut screen,
            battle,
            data,
            &mut animations,
            preferences.applied().alternate_mouse,
        );
        let map = data.map_preview.replace(".tga", ".map").replace('/', "\\");
        if !battle.commands.journal.replaying()
            && let Err(error) = data.preferences.records.report(&battle.simulation, &map)
        {
            eprintln!("Unable to save skirmish records: {error}");
        }
    }
    if !battle.commands.journal.replaying() && !battle.observing_from_start() {
        for mut panel in &mut advice_panels {
            panel.set_if_neq(Visibility::Inherited);
        }
    }
    let width = crate::playtest_ui::window_geometry::render_rect(
        data.results.windows["ScoreScreen.wnd:ListboxWarschoolAdvice"].area,
        window.physical_size().as_vec2(),
    )
    .width();
    for (mut label, mut node, mut shadow) in &mut advice_text {
        shadow.offset = Vec2::splat(window.scale_factor().recip());
        let text = screen.advice.as_deref().unwrap_or("");
        if label.0 != text {
            label.0.clear();
            label.0.push_str(text);
        }
        node.position_type = PositionType::Absolute;
        node.left = px(5.0 / window.scale_factor());
        node.top = px(4.0 / window.scale_factor());
        // GadgetListBox::addEntry subtracts TEXT_WIDTH_OFFSET (7 render pixels).
        node.width = px((width - 7.0).max(0.0) / window.scale_factor());
    }
    for (cell, mut text, mut color) in &mut fields {
        let Some(&owner) = screen.rows.get(cell.row) else {
            text.0.clear();
            continue;
        };
        let stats = &battle.simulation.players[owner].statistics;
        let values = [
            stats.units_built,
            stats.units_lost,
            stats.units_destroyed,
            stats.buildings_built,
            stats.buildings_lost,
            stats.buildings_destroyed,
            stats.money_earned,
        ];
        text.0 = cell.column.map_or_else(
            || player_name(battle, data, owner).to_owned(),
            |column| values[column].to_string(),
        );
        let [red, green, blue] = data.results.colors
            [battle.simulation.player_colors[owner].expect("occupied score row has a color")];
        color.0 = Color::srgb(red, green, blue);
    }
    for (row, mut image, mut node) in &mut icons {
        let Some(&owner) = screen.rows.get(row.0) else {
            node.display = Display::None;
            continue;
        };
        node.display = Display::Flex;
        let faction = faction_index(battle.simulation.players[owner].faction);
        *image = data.image(&data.results.side_icons[faction]);
    }
}

pub fn player_name<'a>(battle: &Match, data: &'a UiData, owner: usize) -> &'a str {
    use generals_sim::skirmish::OpponentDifficulty;
    if owner == 0 && !battle.observing_from_start() {
        return &data.preferences.name;
    }
    data.label(match battle.simulation.slots[owner].difficulty {
        Some(OpponentDifficulty::Easy) => "GUI:EasyAI",
        Some(OpponentDifficulty::Normal) => "GUI:MediumAI",
        Some(OpponentDifficulty::Hard) => "GUI:HardAI",
        None => "GUI:Closed",
    })
}

pub fn keys(
    screen: Res<ResultsScreen>,
    data: Res<UiData>,
    mut battle: ResMut<Match>,
    mut menu: ResMut<Menu>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    let screen = screen.into_inner();
    let data = data.into_inner();
    if !battle.started || !screen.scores() || menu.library_open() {
        return;
    }
    keys.clear_just_pressed(KeyCode::Escape);
    if keys.just_released(KeyCode::Escape) {
        menu::activate(&Action::ConfirmMenu, &mut menu, &mut battle, data);
        keys.clear_just_released(KeyCode::Escape);
    }
}

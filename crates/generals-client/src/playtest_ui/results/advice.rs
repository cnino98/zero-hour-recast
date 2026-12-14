//! Native `AcademyStats` one-tip selection consumes all of its choosing pass.
use super::{Label, Layer, Match, ResultsScreen, UiData, at, label};
use bevy::prelude::*;

#[derive(Component)]
pub struct Advice;
#[derive(Component)]
pub struct Panel;

pub(super) fn choose<'a>(
    candidates: &'a [&'a str],
    mut sample: impl FnMut(u32) -> u32,
) -> Option<&'a str> {
    let mut chosen = None;
    for (index, &candidate) in candidates.iter().enumerate() {
        let remaining = u32::try_from(candidates.len() - index).expect("native advice candidates");
        // Both the negative-bound counting pass and a singleton choosing range
        // return immediately in GetGameClientRandomValue, consuming no seed.
        let value = if remaining == 1 {
            0
        } else {
            sample(remaining - 1)
        };
        if value == 0 && chosen.is_none() {
            chosen = Some(candidate);
        }
    }
    chosen
}

pub(super) fn populate(
    screen: &mut ResultsScreen,
    battle: &Match,
    data: &UiData,
    animations: &mut crate::model_animation::Animations,
    alternate: bool,
) {
    screen.advice = None;
    if battle.observing_from_start() || battle.commands.journal.replaying() {
        return;
    }
    for tier in 0..3 {
        let candidates = battle.simulation.academy_advice_tier(0, tier, alternate);
        if let Some(label) = choose(&candidates, |high| {
            animations.effect_integer(battle.generation, [0, high])
        }) {
            screen.advice = Some(format!(
                "\n\n{}",
                crate::control_bar::tooltips::fetch(&data.labels, label)
            ));
            break;
        }
    }
}

pub(super) fn setup(commands: &mut Commands, data: &UiData) {
    let source = &data.results.windows["ScoreScreen.wnd:ListboxWarschoolAdvice"];
    let parent = commands
        .spawn((
            Panel,
            super::super::window_geometry::WindowRect(source.area),
            Node {
                overflow: Overflow::clip(),
                ..at(source.area)
            },
            ZIndex(62),
        ))
        .id();
    if let Some(image) = &source.image {
        commands
            .entity(parent)
            .insert(data.image(image).with_mode(NodeImageMode::Stretch));
    }
    let child = commands
        .spawn((
            Advice,
            Label,
            Text::new(""),
            crate::playtest_ui::FontPoints(source.font_size),
            data.window_fonts
                .window("ScoreScreen.wnd:ListboxWarschoolAdvice"),
            TextColor(source.text_color),
            TextShadow {
                offset: Vec2::ONE,
                color: source.text_border,
            },
            Node {
                width: percent(100),
                ..default()
            },
            ZIndex(1),
        ))
        .id();
    commands.entity(parent).add_child(child);
    let title = label(commands, data, "StaticTextWarSchool", None);
    commands.entity(title).remove::<Layer>().insert(Panel);
}

#[cfg(test)]
mod tests {
    use super::choose;
    #[test]
    fn one_tip_choosing_pass_keeps_consuming_after_selection_and_singleton_consumes_nothing() {
        let mut highs = Vec::new();
        let mut values = [3, 0, 1].into_iter();
        let chosen = choose(&["radar", "peons", "capture", "power"], |high| {
            highs.push(high);
            values.next().unwrap()
        });
        assert_eq!(chosen, Some("peons"));
        assert_eq!(highs, [3, 2, 1]);
        assert_eq!(
            choose(&["only"], |_| panic!("singleton consumes no client seed")),
            Some("only")
        );
        assert_eq!(
            choose(&[], |_| panic!("empty tier consumes no client seed")),
            None
        );
    }
}

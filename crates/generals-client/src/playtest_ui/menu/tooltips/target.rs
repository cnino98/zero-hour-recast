//! Tooltip owner and native dynamic list/map/honor text selection.
use super::{Action, Context, Dropdown, Duration, Page, UiData};
use bevy::prelude::{Interaction, Vec2};

pub(super) struct Target {
    pub text: String,
    pub delay: Option<Duration>,
    pub width: f32,
}

pub(super) fn find(context: &Context, point: Vec2) -> Option<Target> {
    let data = &context.data;
    let menu = &context.menu;
    let chooser = context.maps.as_ref().is_some_and(|maps| maps.open);
    for (action, interaction, node, transform, visible) in &context.actions {
        if *interaction == Interaction::None
            || !visible.get()
            || !node.contains_point(*transform, point)
        {
            continue;
        }
        match *action {
            Action::Library(crate::playtest_ui::library::Action::Row(row)) => {
                if let Page::Library(browser) = &menu.page
                    && let Some(text) = browser.replay_tip(row)
                {
                    return Some(Target {
                        text: text.to_owned(),
                        delay: None,
                        width: 1.5,
                    });
                }
            }
            Action::ChooseFaction { slot, faction }
                if menu.open == Some(Dropdown::Faction(slot)) =>
            {
                return Some(Target {
                    text: faction_text(data, faction),
                    delay: Some(Duration::ZERO),
                    width: 1.0,
                });
            }
            Action::ToggleDropdown(Dropdown::Faction(slot))
                if !chooser && menu.open.is_none() && menu.enabled(Dropdown::Faction(slot)) =>
            {
                return Some(Target {
                    text: faction_text(data, menu.factions[slot]),
                    delay: None,
                    width: 1.0,
                });
            }
            Action::ChooseStart(position) if !chooser && menu.open.is_none() => {
                let text = menu
                    .starts
                    .iter()
                    .position(|start| *start == Some(position))
                    .filter(|&owner| menu.factions[owner].is_some())
                    .map_or_else(
                        || label(data, "TOOLTIP:StartPosition"),
                        |owner| {
                            label(data, "TOOLTIP:StartPositionN")
                                .replace("%d", &(owner + 1).to_string())
                        },
                    );
                return Some(Target {
                    text,
                    delay: None,
                    width: 1.0,
                });
            }
            Action::MapRow(row) if chooser => {
                let maps = context.maps.as_ref()?;
                let map = maps.entry_at_row(row)?;
                let success = data
                    .preferences
                    .records
                    .map_success(&map.path, map.capacity);
                let tag = [
                    "TOOLTIP:MapNoSuccess",
                    "TOOLTIP:MapEasySuccess",
                    "TOOLTIP:MapMediumSuccess",
                    "TOOLTIP:MapHardSuccess",
                    "TOOLTIP:MapMaxBrutalSuccess",
                ][success];
                return Some(Target {
                    text: label(data, tag),
                    delay: None,
                    width: 1.0,
                });
            }
            _ => {}
        }
    }
    if let Some(target) = honors_and_preview(context, point, chooser) {
        return Some(target);
    }
    generic(context, point, chooser)
}

fn generic(context: &Context, point: Vec2, chooser: bool) -> Option<Target> {
    let data = &context.data;
    let menu = &context.menu;
    let render = context.window.physical_size().as_vec2();
    let point = point
        * Vec2::new(
            crate::playtest_ui::UI_DESIGN_WIDTH,
            crate::playtest_ui::UI_DESIGN_HEIGHT,
        )
        / render;
    data.tooltips
        .windows
        .iter()
        .rev()
        .find(|tip| {
            let owner = if menu.options_open {
                "OptionsMenu.wnd:"
            } else if chooser {
                "SkirmishMapSelectMenu.wnd:"
            } else if !matches!(menu.page, Page::Skirmish) {
                "MainMenu.wnd:"
            } else if menu.open.is_none() {
                "SkirmishGameOptionsMenu.wnd:"
            } else {
                ""
            };
            !owner.is_empty()
                && tip.name.starts_with(owner)
                && tip.area.contains(point)
                && shell_tip_visible(&menu.page, &tip.name)
                && context
                    .bounds
                    .iter()
                    .any(|(area, visible)| area.0 == tip.area && visible.get())
        })
        .map(|tip| Target {
            text: tip.text.clone(),
            delay: tip.delay,
            width: 1.0,
        })
}

fn faction_text(data: &UiData, faction: Option<generals_sim::skirmish::Faction>) -> String {
    faction.map_or_else(
        || label(data, "TOOLTIP:BioStrategyLong_Random"),
        |faction| {
            data.factions
                .iter()
                .find(|choice| choice.faction == faction)
                .map_or_else(String::new, |choice| choice.tooltip.clone())
        },
    )
}

fn honors_and_preview(context: &Context, point: Vec2, chooser: bool) -> Option<Target> {
    let data = &context.data;
    let menu = &context.menu;
    if matches!(menu.page, Page::Skirmish) && !chooser && menu.open.is_none() && !menu.options_open
    {
        let honors = data
            .preferences
            .records
            .honors_view(context.maps.as_deref());
        for (index, node, transform, visible) in &context.honors {
            if visible.get() && node.contains_point(*transform, point) {
                let honor = honors.get(index.0)?;
                let tag = data
                    .preferences
                    .records
                    .honor_tooltip(index.0, honor.enabled);
                return Some(Target {
                    text: label(data, &tag),
                    delay: None,
                    width: 1.5,
                });
            }
        }
        if let Some(maps) = context.maps.as_ref()
            && let Some(tag) = maps.preview_tooltip(data, point, &context.window)
        {
            return Some(Target {
                text: label(data, tag),
                delay: None,
                width: 1.0,
            });
        }
    }
    None
}

fn label(data: &UiData, tag: &str) -> String {
    crate::control_bar::tooltips::fetch(&data.labels, tag)
}

// Native WindowManager tooltip traversal visits only the active menu's windows.
// A visible window with matching coordinates does not make an inactive sibling visible.
fn shell_tip_visible(page: &Page, name: &str) -> bool {
    let Some(name) = name.strip_prefix("MainMenu.wnd:") else {
        return true;
    };
    match page {
        Page::Main => matches!(
            name,
            "ButtonSinglePlayer"
                | "ButtonExit"
                | "ButtonOptions"
                | "ButtonLoadReplay"
                | "ButtonCredits"
        ),
        Page::SinglePlayer => matches!(name, "ButtonSingleBack" | "ButtonSkirmish"),
        Page::LoadReplay => matches!(
            name,
            "ButtonLoadReplayBack" | "ButtonReplay" | "ButtonLoadGame"
        ),
        Page::Skirmish | Page::Library(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_campaign_window_cannot_supply_tooltip_for_visible_shell_sibling() {
        for page in [
            Page::Main,
            Page::SinglePlayer,
            Page::LoadReplay,
            Page::Skirmish,
        ] {
            assert!(!shell_tip_visible(&page, "MainMenu.wnd:ButtonChina"));
            assert!(!shell_tip_visible(&page, "MainMenu.wnd:ButtonGLA"));
            assert!(!shell_tip_visible(&page, "MainMenu.wnd:ButtonUSA"));
        }
        assert!(shell_tip_visible(
            &Page::SinglePlayer,
            "MainMenu.wnd:ButtonSkirmish"
        ));
        assert!(!shell_tip_visible(
            &Page::Main,
            "MainMenu.wnd:ButtonSkirmish"
        ));
        assert!(shell_tip_visible(
            &Page::Main,
            "MainMenu.wnd:ButtonSinglePlayer"
        ));
        assert!(shell_tip_visible(
            &Page::LoadReplay,
            "MainMenu.wnd:ButtonLoadGame"
        ));
    }
}

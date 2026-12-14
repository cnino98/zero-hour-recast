//! Bounded native traversal through actual shell, chooser, error and load controls.
use crate::playtest_ui::Action;
#[cfg(local_validation)]
use crate::{
    content::map_selection::{Admission, MapSelection},
    playtest::{Match, startup::Shell},
    playtest_ui::Menu,
    playtest_view::Capture,
};
#[cfg(local_validation)]
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    window::{CursorMoved, PrimaryWindow, WindowEvent},
};

#[cfg(local_validation)]
const REJECTED_MAP: &str = "user-maps/invalid map/invalid map.map";

#[derive(Resource)]
#[cfg(local_validation)]
struct Check {
    stage: u8,
    phase: u8,
    began: Option<f64>,
    build: Option<BuildCheck>,
    changing_category: bool,
}

#[cfg(local_validation)]
struct BuildCheck {
    builder: usize,
    product: usize,
    slot: usize,
    point: Option<Vec2>,
    site: Option<Vec2>,
    cash: u32,
    foundation: Option<usize>,
    admitted: Option<u64>,
}

#[cfg(local_validation)]
pub fn register(app: &mut App) {
    app.insert_resource(Check {
        stage: 0,
        phase: 0,
        began: None,
        build: None,
        changing_category: false,
    });
    app.world_mut()
        .resource_mut::<Capture>()
        .wait_for_scenario();
    app.add_systems(First, step);
}

#[cfg(local_validation)]
fn step(world: &mut World) {
    world.resource_scope(|world, mut check: Mut<Check>| {
        if check.stage == 26 {
            return;
        }
        if let Err(reason) = advance(world, &mut check) {
            error!(
                "Native shell flow failed: stage={} phase={}: {reason}",
                check.stage, check.phase
            );
            check.stage = 26;
            world.write_message(AppExit::error());
        }
    });
}

#[cfg(local_validation)]
fn next(check: &mut Check) {
    check.stage += 1;
    check.phase = 0;
    eprintln!("Native shell flow: stage={}", check.stage);
}

#[cfg(local_validation)]
fn snapshot(world: &mut World, check: &mut Check, name: &'static str) {
    world.resource_mut::<Capture>().intermediate(name);
    next(check);
}

#[cfg(local_validation)]
fn advance(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    let now = world.resource::<Time<Real>>().elapsed_secs_f64();
    if now - *check.began.get_or_insert(now) > 180.0 {
        return Err("shell traversal timed out");
    }
    if check.stage <= 18 && world.get_resource::<Match>().is_some_and(Match::in_game) {
        return Err("a gameplay world was installed before the accepted Start");
    }
    if !world.resource::<Capture>().ready_for_scenario() {
        return Ok(());
    }
    match check.stage {
        0 => snapshot(world, check, "shell-flow-menu.png"),
        1 | 3 | 4 | 5 | 7 | 9 | 10 | 12 | 13 | 15 | 17 => {
            click_stage(world, check)?;
        }
        2 if world.resource::<Menu>().options_open => {
            snapshot(world, check, "shell-flow-options.png");
        }
        6 if world.contains_resource::<MapSelection>() => {
            world.resource_mut::<Menu>().factions[0] = Some(generals_sim::skirmish::Faction::Usa);
            if world
                .resource::<MapSelection>()
                .maps
                .iter()
                .any(|entry| !matches!(entry.admission, Admission::Unknown))
            {
                return Err("metadata-only setup admitted a map");
            }
            snapshot(world, check, "shell-flow-setup.png");
        }
        8 | 14 => {
            let path = if check.stage == 8 {
                REJECTED_MAP.to_owned()
            } else {
                crate::playtest::MAP_NAME.replace('\\', "/").to_lowercase()
            };
            if select_map(world, check, &path)? {
                next(check);
            }
        }
        11 if world.resource::<Menu>().confirmation
            == Some(super::super::menu::Confirmation::MapUnavailable) =>
        {
            if world.resource::<Shell>().loading() {
                return Err("rejected map retained a worker");
            }
            let maps = world.resource::<MapSelection>();
            if !maps.maps[maps.current]
                .admission
                .rejection()
                .is_some_and(|reason| reason.contains("Malformed map-local INI"))
            {
                return Err("original invalid-map error did not reach the dialog");
            }
            snapshot(world, check, "shell-flow-error.png");
        }
        16 if !world.resource::<MapSelection>().open => {
            snapshot(world, check, "shell-flow-selected.png");
        }
        18 if super::loading::ready(world) => {
            eprintln!("SHELL_FLOW_LOADING original_layout=MultiplayerLoadScreen.wnd");
            snapshot(world, check, "shell-flow-loading.png");
        }
        19 => finish(world, check)?,
        20..=25 => advance_build(world, check)?,
        _ => {}
    }
    Ok(())
}

#[cfg(local_validation)]
fn finish(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    let Some(battle) = world.get_resource::<Match>() else {
        return Ok(());
    };
    if !battle.in_game() {
        return Err("accepted map did not start its real configured match");
    }
    let resolved = world
        .resource::<Shell>()
        .loading_slots()
        .ok_or("original loading slots absent")?;
    if !loading_matches_match(&battle.simulation, resolved) {
        return Err("original loading choices differ from the started match");
    }
    let maps = world.resource::<MapSelection>();
    if !maps.maps[maps.current].admission.is_verified() {
        return Err("real match lacks strict admission");
    }
    if world
        .query_filtered::<Entity, With<crate::playtest_view::WorldCamera>>()
        .iter(world)
        .next()
        .is_none()
    {
        return Err("committed match lacks its original world camera");
    }
    let models = world
        .query_filtered::<Entity, With<crate::model_animation::AnimatedPart>>()
        .iter(world)
        .count();
    if models == 0 {
        return Ok(());
    }
    eprintln!(
        "SHELL_FLOW_RENDERED actual_mouse=true options=true metadata_without_match=true rejected_map_dialog=true rejected_map_retry=true original_loading_screen=true resolved_slots=true original_models={models}"
    );
    next(check);
    Ok(())
}

#[cfg(local_validation)]
fn loading_matches_match(
    game: &generals_sim::skirmish::Skirmish,
    resolved: &generals_sim::skirmish::ResolvedSlots,
) -> bool {
    use generals_sim::skirmish::Faction;

    // LoadScreen.cpp maps each occupied lobby slot to a compact display row.
    // The simulation retains original owner indices, but trims unused trailing
    // choices and appends neutral/map-authored players outside that owner span.
    let choices = game.original_lobby_slots();
    let owners = game.slots.len();
    resolved.factions.len() == choices.len()
        && resolved.colors.len() == choices.len()
        && resolved.start_positions.len() == choices.len() + 1
        && game.player_colors.len() == owners
        && game.start_positions.len() == owners + 1
        && game.start_positions[owners].is_none()
        && choices.iter().skip(owners).all(|slot| !slot.occupied)
        && (0..owners).all(|owner| {
            game.slots[owner].occupied == choices.get(owner).is_some_and(|slot| slot.occupied)
                && game.players[owner].faction
                    == resolved
                        .factions
                        .get(owner)
                        .copied()
                        .unwrap_or(Faction::Civilian)
                && game.player_colors[owner] == resolved.colors.get(owner).copied().flatten()
                && game.start_positions[owner]
                    == resolved.start_positions.get(owner).copied().flatten()
        })
}

#[cfg(local_validation)]
fn advance_build(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    match check.stage {
        20 => prepare_build(world, check)?,
        21 => {
            let slot = check
                .build
                .as_ref()
                .ok_or("missing fresh builder check")?
                .slot;
            if click(
                world,
                &mut check.phase,
                |action| matches!(action, Action::Slot(index) if *index == slot),
            )? {
                next(check);
            }
        }
        22 => plan_build(world, check)?,
        23 => click_build_ground(world, check)?,
        24 => {
            if verify_build(world, check)? {
                snapshot(world, check, "shell-flow-paid-build.png");
            }
        }
        25 => {
            let id = check
                .build
                .as_ref()
                .and_then(|build| build.foundation)
                .ok_or("missing paid foundation")?;
            let game = &world.resource::<Match>().simulation;
            if !game.entities[id].alive() {
                return Err("paid Power Plant was destroyed before completion");
            }
            if game.entities[id].complete() {
                eprintln!(
                    "SHELL_FLOW_BUILD_FINISHED template=AmericaPowerPlant object={id} tick={}",
                    game.tick
                );
                world.resource_mut::<Capture>().finish_scenario();
                next(check);
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[cfg(local_validation)]
fn prepare_build(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    let builder = {
        let mut battle = world.resource_mut::<Match>();
        if battle.simulation.players[0].faction != generals_sim::skirmish::Faction::Usa {
            return Err("fresh shell human is not USA");
        }
        let builder = battle
            .simulation
            .entities
            .iter()
            .position(|unit| {
                unit.owner == 0
                    && unit.alive()
                    && battle.simulation.catalog[unit.type_index].name == "AmericaVehicleDozer"
            })
            .ok_or("fresh shell lacks owned USA Dozer")?;
        battle.select_objects(&[builder], true);
        builder
    };
    world.resource_scope(
        |world, mut battle: Mut<Match>| -> Result<(), &'static str> {
            let data = world.resource::<crate::control_bar::UiData>();
            let (slot, product) = (1..=14)
                .find_map(|slot| {
                    let command = super::super::selected_command(&battle, data, slot)?;
                    let crate::control_bar::CommandAction::Produce(product) = command.action else {
                        return None;
                    };
                    (battle.simulation.catalog[product].name == "AmericaPowerPlant")
                        .then_some((slot, product))
                })
                .ok_or("fresh USA Dozer lacks original Power Plant command")?;
            let command = super::super::selected_command(&battle, data, slot)
                .ok_or("Power Plant command disappeared")?;
            if !super::super::command_icons::available(&mut battle, command) {
                return Err("fresh USA Power Plant is unavailable");
            }
            check.build = Some(BuildCheck {
                builder,
                product,
                slot,
                point: None,
                site: None,
                foundation: None,
                admitted: None,
                cash: battle.simulation.players[0].cash,
            });
            Ok(())
        },
    )?;
    next(check);
    Ok(())
}

#[cfg(local_validation)]
fn plan_build(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    let build = check.build.as_mut().ok_or("missing fresh builder check")?;
    let mut window_query = world.query_filtered::<&Window, With<PrimaryWindow>>();
    let mut camera_query = world
        .query_filtered::<(&Camera, &GlobalTransform, &Projection), With<crate::playtest_view::WorldCamera>>();
    let battle = world.resource::<Match>();
    let placement = battle
        .placing
        .as_ref()
        .ok_or("real Power Plant HUD click did not enter placement")?;
    if placement.type_index != build.product || battle.selected != [build.builder] {
        return Err("HUD click bound placement to the wrong USA object");
    }
    let terrain = world.resource::<crate::world::terrain::Terrain>();
    let data = world.resource::<crate::control_bar::UiData>();
    let promotions = world.resource::<super::super::PromotionTransition>();
    let window = window_query
        .single(world)
        .map_err(|_| "primary window missing")?;
    let (camera, transform, projection) = camera_query
        .single(world)
        .map_err(|_| "world camera missing")?;
    let mut nearest: Option<(f32, Vec2, Vec2)> = None;
    let home = Vec2::from_array(battle.simulation.entities[build.builder].position);
    let angle = battle.simulation.catalog[build.product].placement_angle;
    for y in (2_u16..100)
        .map(|value| f32::from(value) * 20.0)
        .take_while(|&value| value < window.height() - 40.0)
    {
        for x in (2_u16..200)
            .map(|value| f32::from(value) * 20.0)
            .take_while(|&value| value < window.width() - 40.0)
        {
            let point = (Vec2::new(x, y) * window.scale_factor())
                .as_ivec2()
                .as_vec2()
                / window.scale_factor();
            if super::super::captures_pointer(
                battle,
                window,
                point,
                data,
                promotions,
                world
                    .get_resource::<crate::playtest_ui::replay_controls::Controls>()
                    .is_none_or(crate::playtest_ui::replay_controls::Controls::bar_visible),
            ) {
                continue;
            }
            let Some(segment) =
                crate::input::picking::pick_segment((camera, transform, projection), point)
            else {
                continue;
            };
            let Some(site) = terrain
                .cast_ray(segment)
                .map(|point| Vec2::new(point.x, -point.z) * 10.0)
            else {
                continue;
            };
            if battle.simulation.can_build_facing(
                build.builder,
                build.product,
                site.to_array(),
                angle,
            ) {
                let distance = site.distance_squared(home);
                if nearest.is_none_or(|(old, _, _)| distance < old) {
                    nearest = Some((distance, point, site));
                }
            }
        }
    }
    let (_, point, site) = nearest.ok_or("fresh USA has no visible legal reachable build site")?;
    build.point = Some(point);
    build.site = Some(site);
    world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .map_err(|_| "primary window missing")?
        .set_cursor_position(Some(point));
    next(check);
    Ok(())
}

#[cfg(local_validation)]
fn click_build_ground(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    let build = check.build.as_mut().ok_or("missing fresh builder check")?;
    if check.phase == 0 {
        let battle = world.resource::<Match>();
        let Some((position, _, legal)) = battle
            .placing
            .as_ref()
            .and_then(crate::input::placement::Placement::pose)
        else {
            return Ok(());
        };
        if !legal || position.distance(build.site.ok_or("missing build site")?) > 0.1 {
            return Err("normal pointer did not show the legal Power Plant preview");
        }
        build.cash = battle.simulation.players[0].cash;
    }
    let (entity, mut window) = world
        .query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>()
        .single_mut(world)
        .map_err(|_| "primary window missing")?;
    window.set_cursor_position(build.point);
    world.write_message(MouseButtonInput {
        button: MouseButton::Left,
        state: if check.phase == 0 {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        },
        window: entity,
    });
    check.phase += 1;
    if check.phase == 2 {
        next(check);
    }
    Ok(())
}

#[cfg(local_validation)]
fn verify_build(world: &World, check: &mut Check) -> Result<bool, &'static str> {
    let build = check.build.as_mut().ok_or("missing fresh builder check")?;
    let battle = world.resource::<Match>();
    let game = &battle.simulation;
    if battle.placing.is_some() {
        return Ok(false);
    }
    // Update dismisses placement when it queues the build; a later FixedUpdate
    // executes it. First can observe either side of that command boundary.
    let admitted = *build.admitted.get_or_insert(game.tick);
    if game.tick <= admitted {
        return Ok(false);
    }
    let site = build.site.ok_or("missing build site")?;
    let mut foundations = game.entities.iter().enumerate().filter(|(_, unit)| {
        unit.alive()
            && unit.owner == 0
            && unit.type_index == build.product
            && Vec2::from_array(unit.position).distance(site) < 0.1
    });
    let (id, unit) = foundations
        .next()
        .ok_or("no Power Plant at the clicked site")?;
    if unit.complete()
        || foundations.next().is_some()
        || build.cash.checked_sub(game.build_cost(0, build.product)) != Some(game.players[0].cash)
    {
        return Err("ordinary USA build did not create one paid human Power Plant foundation");
    }
    build.foundation = Some(id);
    eprintln!(
        "SHELL_FLOW_PAID_BUILD actual_mouse=true faction=USA template=AmericaPowerPlant builder={} site={:?} cost={} cash_before={} cash_after={}",
        build.builder,
        site,
        game.build_cost(0, build.product),
        build.cash,
        game.players[0].cash
    );
    Ok(true)
}

#[cfg(local_validation)]
fn click_stage(world: &mut World, check: &mut Check) -> Result<(), &'static str> {
    let stage = check.stage;
    if click(world, &mut check.phase, |action| {
        matches!(
            (stage, action),
            (1, Action::Options)
                | (3, Action::OptionsBack)
                | (4, Action::SinglePlayer)
                | (5, Action::Skirmish)
                | (7 | 13, Action::SelectMap)
                | (9 | 15, Action::MapAccept)
                | (10 | 17, Action::Start)
                | (12, Action::CancelConfirmation)
        )
    })? {
        next(check);
    }
    Ok(())
}

#[cfg(local_validation)]
fn select_map(world: &mut World, check: &mut Check, path: &str) -> Result<bool, &'static str> {
    if !world.resource::<MapSelection>().open {
        return Ok(false);
    }
    let custom = path.starts_with("user-maps/");
    if check.changing_category || world.resource::<MapSelection>().user_maps != custom {
        check.changing_category = true;
        if click(
            world,
            &mut check.phase,
            |action| matches!(action, Action::MapCategory(category) if *category == custom),
        )? {
            check.changing_category = false;
            if world.resource::<MapSelection>().user_maps != custom {
                return Err("original map category click did not change the list");
            }
        }
        return Ok(false);
    }
    let wanted = world
        .resource::<MapSelection>()
        .maps
        .iter()
        .filter(|entry| entry.path.starts_with("user-maps/") == custom)
        .position(|entry| entry.path == path)
        .ok_or("native shell map fixture absent")?;
    let mut rows = world.query::<(
        &Action,
        &InheritedVisibility,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&CalculatedClip>,
    )>();
    let visible: Vec<_> = rows
        .iter(world)
        .filter_map(|(action, visible, node, transform, clip)| {
            if let Action::MapRow(row) = action {
                (visible.get()
                    && visible_click_point(
                        transform.translation,
                        node.size(),
                        clip.map(|clip| clip.clip),
                    )
                    .is_some())
                .then_some(*row)
            } else {
                None
            }
        })
        .collect();
    if visible.contains(&wanted) {
        return click(
            world,
            &mut check.phase,
            |action| matches!(action, Action::MapRow(row) if *row == wanted),
        );
    }
    if let Some(first) = visible.iter().min() {
        let area = world.resource::<crate::control_bar::UiData>().windows["SkirmishMapSelectMenu.wnd:ListboxMap"];
        let (entity, mut window) = world
            .query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>()
            .single_mut(world)
            .map_err(|_| "primary window missing")?;
        let point = area.center() * Vec2::new(window.width() / 800.0, window.height() / 600.0);
        window.set_cursor_position(Some(point));
        world.write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: if wanted < *first { 1.0 } else { -1.0 },
            window: entity,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
    }
    Ok(false)
}

#[cfg(any(test, local_validation))]
fn visible_click_point(center: Vec2, size: Vec2, clip: Option<Rect>) -> Option<Vec2> {
    let bounds = Rect::from_center_size(center, size);
    let visible = clip.map_or(bounds, |clip| bounds.intersect(clip));
    visible
        .size()
        .cmpgt(Vec2::ZERO)
        .all()
        .then_some(visible.center())
}

#[cfg(any(test, local_validation))]
pub fn click(
    world: &mut World,
    phase: &mut u8,
    target: impl Fn(&Action) -> bool,
) -> Result<bool, &'static str> {
    if *phase == 3 {
        *phase = 0;
        return Ok(true);
    }
    let point = world
        .query::<(
            &Action,
            &Interaction,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&CalculatedClip>,
        )>()
        .iter(world)
        .find_map(|(action, interaction, node, transform, visible, clip)| {
            if !target(action) || !visible.get() || node.is_empty() {
                return None;
            }
            visible_click_point(
                transform.translation,
                node.size(),
                clip.map(|clip| clip.clip),
            )
            .map(|point| (point, *interaction))
        });
    let Some((point, interaction)) = point else {
        return Ok(false);
    };
    let (entity, mut window) = world
        .query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>()
        .single_mut(world)
        .map_err(|_| "primary window missing")?;
    let scale = window.scale_factor();
    window.set_cursor_position(Some(point / scale));
    let state = match *phase {
        0 => {
            *phase = 1;
            return Ok(false);
        }
        1 if interaction == Interaction::Hovered => ButtonState::Pressed,
        2 if interaction == Interaction::Pressed => ButtonState::Released,
        _ => return Ok(false),
    };
    let input = MouseButtonInput {
        button: MouseButton::Left,
        state,
        window: entity,
    };
    let position = world
        .get::<Window>(input.window)
        .and_then(Window::cursor_position)
        .ok_or("native UI pointer is outside the window")?;
    world.write_message(WindowEvent::CursorMoved(CursorMoved {
        window: input.window,
        position,
        delta: None,
    }));
    world.write_message(WindowEvent::MouseButtonInput(input));
    world.write_message(input);
    *phase += 1;
    Ok(false)
}

#[derive(Resource)]
#[cfg(local_validation)]
struct MenuProbes {
    next: usize,
    output: std::path::PathBuf,
}

#[cfg(local_validation)]
pub fn register_menu_probes(app: &mut App, output: std::path::PathBuf) {
    use bevy::render::view::screenshot::Screenshot;

    app.insert_resource(MenuProbes { next: 0, output });
    // Update may already have requested the verified frame. Bevy drops
    // duplicate targets within one extraction, so the optional probe waits.
    app.add_systems(
        Last,
        probe_menu.run_if(not(any_with_component::<Screenshot>)),
    );
}

#[cfg(local_validation)]
fn probe_menu(
    mut commands: Commands,
    shell: Res<Shell>,
    mut probes: ResMut<MenuProbes>,
    surface: Res<crate::playtest_view::CaptureSurface>,
) {
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    const TARGETS: [(f64, &str); 3] = [
        (750.0, "shell-menu-probe-0750ms.png"),
        (1500.0, "shell-menu-probe-1500ms.png"),
        (3000.0, "shell-menu-probe-3000ms.png"),
    ];
    let Some(&(target_ms, filename)) = TARGETS.get(probes.next) else {
        return;
    };
    let requested_ms = shell.into_inner().startup_elapsed_ms();
    if requested_ms < target_ms || !surface.into_inner().can_capture() {
        return;
    }
    probes.next += 1;
    let path = probes.output.join(filename);
    eprintln!(
        "EARLY_SHELL_PROBE_REQUEST target_ms={target_ms:.0} actual_ms={requested_ms:.3} path={} verified=false",
        path.display()
    );
    // These readbacks are explicitly unverified observations. They never change
    // Capture state or contribute to the strict final screenshot's acceptance.
    commands.spawn(Screenshot::primary_window()).observe(
        move |mut event: On<ScreenshotCaptured>, shell: Res<Shell>| {
            let captured_ms = shell.startup_elapsed_ms();
            let result = std::mem::take(&mut event.image).try_into_dynamic()
                .map_err(|error| error.to_string())
                .and_then(|image| image.to_rgb8().save(&path).map_err(|error| error.to_string()));
            match result {
                Ok(()) => eprintln!("EARLY_SHELL_PROBE_SAVED target_ms={target_ms:.0} requested_ms={requested_ms:.3} callback_ms={captured_ms:.3} path={} verified=false", path.display()),
                Err(error) => eprintln!("EARLY_SHELL_PROBE_FAILED target_ms={target_ms:.0} requested_ms={requested_ms:.3} callback_ms={captured_ms:.3}: {error}"),
            }
        },
    );
}

#[cfg(all(test, local_validation))]
mod loading_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/verification/loading_tests.rs"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(local_validation)]
    use crate::{
        input,
        validation::skirmish_verification::{construction_position, friendly_entity},
    };
    #[cfg(local_validation)]
    use generals_sim::skirmish::{Faction, Kind};

    #[cfg(local_validation)]
    #[test]
    fn early_probe_yields_to_a_verified_screenshot_in_the_same_update() {
        use bevy::render::view::screenshot::Screenshot;
        let mut app = App::new();
        super::register_menu_probes(&mut app, std::path::PathBuf::new());
        app.add_systems(Update, |mut commands: Commands| {
            commands.spawn(Screenshot::primary_window());
        });
        // No shell is needed. A pending capture must prevent probe execution.
        app.update();
        assert_eq!(app.world().resource::<super::MenuProbes>().next, 0);
        let world = app.world_mut();
        assert_eq!(world.query::<&Screenshot>().iter(world).count(), 1);
    }

    #[test]
    fn shell_click_uses_clipped_intersection_and_rejects_fully_clipped_targets() {
        let clip = Rect::new(330.0, 195.0, 926.0, 393.0);
        let partial = Rect::new(330.0, 386.0, 926.0, 408.0);
        assert_eq!(
            visible_click_point(partial.center(), partial.size(), Some(clip)),
            Some(Vec2::new(628.0, 389.5)),
        );

        let hidden = Rect::new(330.0, 394.0, 926.0, 416.0);
        assert_eq!(
            visible_click_point(hidden.center(), hidden.size(), Some(clip)),
            None,
        );

        let mut world = World::new();
        let window = world.spawn((Window::default(), PrimaryWindow)).id();
        world.spawn((
            Action::MapRow(12),
            Interaction::None,
            ComputedNode {
                size: partial.size(),
                ..default()
            },
            UiGlobalTransform::from_translation(partial.center()),
            InheritedVisibility::VISIBLE,
            CalculatedClip { clip },
        ));
        let mut phase = 0;
        assert!(
            !click(&mut world, &mut phase, |action| matches!(
                action,
                Action::MapRow(12)
            ))
            .unwrap()
        );
        assert_eq!(phase, 1);
        assert_eq!(
            world.get::<Window>(window).unwrap().cursor_position(),
            Some(Vec2::new(628.0, 389.5))
        );
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest_ui/shell/verification/tests/installed_items.rs"
    ));
}

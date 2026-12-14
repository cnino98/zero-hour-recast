# Finding and changing game code

The client depends on two independent libraries. A change to the way a file is
decoded belongs in [generals-assets](crates/generals-assets/src/lib.rs). A
change to what a unit does belongs in [generals-sim](crates/generals-sim/src/lib.rs).
[generals-client](crates/generals-client/src/main.rs) connects them and owns
Bevy, platform services, input, rendering and audio. Both libraries can be
tested without starting Bevy or installing the game.

## From installed data to a match

1. The [asset readers](crates/generals-assets/src/virtual_assets.rs) resolve
   loose files and archives. Format readers validate byte ranges and preserve
   source units. For example, [W3D](crates/generals-assets/src/w3d.rs) exposes
   the model types, while binary chunks, mesh data, hierarchy and pose
   evaluation have separate readers.
2. [Map loading](crates/generals-client/src/playtest/map_loading.rs) stages
   map overrides, navigation, world objects, art, audio and controls.
   [Content adapters](crates/generals-client/src/content.rs) interpret the
   source files for the selected scenario.
3. [Catalog assembly](crates/generals-client/src/skirmish_data/catalog.rs)
   combines the faction roster, [unit templates](crates/generals-client/src/skirmish_data/unit_template.rs)
   and [model bindings](crates/generals-client/src/skirmish_data/model_binding.rs).
   The importer groups in [skirmish_data](crates/generals-client/src/skirmish_data.rs)
   own the INI interpretation for each family of behaviors. The simulation
   receives typed rules. It never opens an archive to answer a gameplay query.
4. [Admission](crates/generals-sim/src/skirmish/admission.rs) checks map and
   catalog invariants. [Match setup](crates/generals-sim/src/skirmish/match_setup.rs)
   creates the world, players and starting objects and owns restart ordering.

## One logic frame

[Client commands](crates/generals-client/src/input/commands.rs) open the
[simulation frame](crates/generals-sim/src/skirmish/frame.rs), apply commands
in order, then finish the frame. A closed frame accepts no commands. The same
30 Hz logic clock drives live play and replay. Rendering can sample a frame
more than once. Only simulation steps advance gameplay.

`Skirmish` holds the match graph and coordinates work that spans multiple
objects or systems. Its [module root](crates/generals-sim/src/skirmish.rs)
preserves the public paths used by the client. Start in the owner below when
changing a rule, then inspect the frame or command layer for ordering.

| Question | Start here |
| --- | --- |
| Can the player issue this order, and what does it replace? | [Command admission](crates/generals-sim/src/skirmish/orders/commands.rs), [order transitions](crates/generals-sim/src/skirmish/orders/order_state.rs), [AI state](crates/generals-sim/src/skirmish/orders/ai_dispatch/entry.rs) |
| When does a queued path run, and where can it go? | [Path scheduling](crates/generals-sim/src/skirmish/navigation/path_service.rs) owns retries and frame budgets. [Grid](crates/generals-sim/src/grid.rs) owns route search. |
| What happens to a foundation, production queue or supply order? | [Construction](crates/generals-sim/src/skirmish/production/construction.rs) and [economy](crates/generals-sim/src/skirmish/production/economy.rs) |
| What selects targets, applies damage and retires objects? | [Combat and projectiles](crates/generals-sim/src/skirmish/armament.rs) and [object lifecycle](crates/generals-sim/src/skirmish/lifecycle.rs) |
| What drives scripted objects and computer players? | [Map scripts](crates/generals-sim/src/skirmish/map_scripts.rs), [named objects](crates/generals-sim/src/skirmish/map_scripts/names.rs) and [opponents](crates/generals-sim/src/skirmish/opponent.rs) |
| What survives a save, and what contributes to replay checksums? | [File format](crates/generals-sim/src/skirmish/persistence.rs), [snapshot](crates/generals-sim/src/skirmish/persistence/state.rs), [validation](crates/generals-sim/src/skirmish/persistence/validate.rs) and [logic digest](crates/generals-sim/src/skirmish/persistence/logic.rs) |

Keep the order of observable effects explicit. For example, the path service
holds the active ring slot until the pathfinding callback returns. An object
can queue a replacement during that callback. Advancing the head first would
change admission when the queue is full. Group IDs, RNG calls, update phase
order and event lifetimes likewise affect later frames.

## From frame to screen

The [Bevy schedule](crates/generals-client/src/playtest/app.rs) registers the
systems. [Scene setup](crates/generals-client/src/playtest_view/scene_setup.rs)
creates the world and pass cameras. [Animation systems](crates/generals-client/src/model_animation/systems.rs)
apply drawable state. [Render resources](crates/generals-client/src/render.rs),
[models](crates/generals-client/src/models.rs), [world](crates/generals-client/src/world.rs)
and [effects](crates/generals-client/src/effects.rs) own their respective
assets and systems. [Audio](crates/generals-client/src/source_audio.rs) consumes
ordered events alongside the visual systems.

On macOS, [shutdown](crates/generals-client/src/playtest/shutdown.rs) stops
fixed updates on a primary close request, releases render surfaces and keeps
the native window ID available for the final event. Systems that request
exit in `Last` must run before `bevy::window::ExitSystems`. Finish the replay
in the same update. Running another update for cleanup can advance gameplay
and submit more GPU work.

For menu work, distinguish the [graphics draft](crates/generals-client/src/playtest_ui/options/graphics.rs),
[input handling](crates/generals-client/src/playtest_ui/options/graphics/input.rs),
[widgets](crates/generals-client/src/playtest_ui/options/graphics/controls.rs)
and [persisted settings](crates/generals-client/src/settings.rs). The draft
must survive a widget rebuild while an edit is pending. The
[control bar](crates/generals-client/src/control_bar.rs) interprets authored
command data and strings. [HUD systems](crates/generals-client/src/hud.rs)
present interaction feedback.

## Conventions for changes

- Put state and the rules for mutating it together. Prefer a method that takes
  an ID, position or tick when that is all it needs. Use a world-level method
  for coordination, such as looking up another object or dispatching callbacks.
- Keep a short helper and its small unit tests beside the owner. Split a file
  when a reader can describe a separate responsibility. Give larger fixtures
  and cross-system scenarios named test modules. Preserve module paths that
  external callers use and keep internal helpers as private as their consumers allow.
- When state moves, check initialization, teardown, restart, save field order,
  restore validation and the logic digest together. A round trip using the same
  new encoder and decoder alone cannot detect a change to an older wire format.
- Move embedded shaders with their registering modules and update literal
  `embedded://` paths. Keep source-extraction paths in [reference checks](tests/reference/)
  aligned with the production implementations they compile.
- The [validation namespace](crates/generals-client/src/validation.rs) is built
  for tests and local validation. The [case registry](crates/generals-client/src/validation/cases.rs)
  supplies diagnostic flags and acceptance inventory. Keep installed scenarios
  external. Ordinary launches reject diagnostic flags.

Run the [checks](tests/README.md) after moving code. The
[architecture tests](tests/acceptance/test_architecture.py) check runtime
dependency direction and shader registrations. For behavior changes, add tests
at the boundary a player or replay can observe.

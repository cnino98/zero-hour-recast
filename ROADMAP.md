# Skirmish roadmap

Zero Hour Recast aims to reproduce local skirmish with the original rules, controls, artwork and audio. The 1.0 scope includes three base factions, nine Generals variants, the original skirmish maps and compatible custom maps. Campaign remains outside the project scope. Multiplayer is excluded from 1.0; its feasibility will be evaluated after 1.0.

## Milestones

| Date | Gameplay and development |
| --- | --- |
| October 2026 | Playable matches with USA, China and GLA, with resource collection, construction, unit orders, combat, AI opponents and victory and defeat reporting. |
| November 1, 2026 | Verified bridge damage, radar refresh, hydrant effects and selected infantry and aircraft effects. Improved path queuing and weapon interactions. |
| November 4, 2026 | Fixed ground build buttons that incorrectly required aircraft parking. Verified a USA Dozer buying and completing a power plant through the original HUD. |
| November 5, 2026 | Prepared the source checkout with game-independent tests and a six-target native CI matrix. Verified a second sortie after rearming in the four-MiG installed check. |
| November 13, 2026 — v0.2.0 | Verified base special-unit behavior, fake-building conversion, stock airfield lifecycles, countermeasures, repair and deliveries. Restored original wheel effects, tracks, borrowed vehicle tread animation, C4 feedback and disguise hover names. Verified aircraft crash bodies, hulks and pilot release. Fixed faded-track mesh retirement and opaque disguise materials. |
| November 14, 2026 — v0.2.1 | Fixed the main-menu startup failure introduced in v0.2.0. Gameplay controls load when a match starts, including C4 icons, hover labels and terrain tracks. Added a normal-startup regression that also checks missing match data is still rejected. |
| 2026-11-21 — local v0.3.0 | Added the base factions’ upgrades and general powers, plus the Particle Cannon, Nuclear Missile and SCUD Storm. Added mine and supply behavior and Saboteur use against superweapons, with original controls and effects. |
| 2026-12-01 — v0.4.0 source checkpoint | Added original map and supported custom-map loading, base skirmish AI, world interactions, radar and observer behavior. Verified seven Hard AIs after human defeat and a natural match outcome with original results. Fixed projectile retirement after victory; retained prompt normal-menu startup. |
| 2026-12-03 — Generals integration | Added all nine Generals variants, including their units, upgrades, powers and AI. Checked each General in game and tested startup and restart across 62 official maps. These checks do not cover every match configuration or establish complete visual parity. The binary version remains 0.4.0. |

## Known issues

- A reported runway zigzag has not yet been reproduced.
- Camera terrain following and clearance still differ from the original; matched captures also show an unresolved apparent-scale difference.
- Broader rendering, animation and audio work remains. The completed General scenes are scoped checks, not full visual parity or a complete regression run.
- Large battles can fall below the 60 FPS target. A November 4 build measured a 22.2 ms median frame time (about 45 FPS) in the 50-units-per-side battle at 3024 × 1890 and a 12.0 ms median in the separate garrisoned-defense test.

## Planned work

Next work follows these passes:

- **P06 — Global rendering, animation and audio:** continue original presentation work across units, effects, terrain, shadows, music, speech and sound.
- **P07 — Menus, settings, camera, saves and replays:** complete the remaining interface and local-player flows.
- **P08 — GeneralsGamePatch overlay:** audit and adopt applicable fixes through an external content overlay so players can keep the original archives intact.
- **P09 — Full regression and sustained performance:** run complete regression coverage, verify full matches and improve large-battle performance against the 60 FPS target.
- Continue remaining unit interactions, reconcile map configurations, AI and visibility across factions, and expand custom-map compatibility.
- **P10 — Post-1.0 feasibility evaluation:** assess Reforged fixes and polish, other open-source gameplay improvements, water and naval features such as battleships, and multiplayer feasibility. Produce recommendations, dependencies and test targets; this evaluation does not commit to shipping these features.

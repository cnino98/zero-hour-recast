use super::*;

#[test]
fn bridge_center_color_fills_pixel_without_neighbor_palette_blending_and_restores_base_mask() {
    let color = [192.0 / 255.0, 100.0 / 255.0, 37.0 / 255.0];
    let pixel = pixel_color(color, [64, 64]);
    let mut paint = Paint::new();
    let index = (63 * 128 + 64) * 4;
    paint.bridges.push(Bridge {
        layer: 2,
        color,
        pixels: vec![(index, pixel)],
        working: true,
    });
    paint.paint();
    let water = [12, 34, 56, 255].repeat(128 * 128);
    assert_eq!(paint.terrain_color(&water, index), pixel);
    assert_eq!(paint.terrain_color(&water, index + 4), [12, 34, 56]);
    assert_eq!(
        &paint.pixels[index..index + 4],
        &[pixel[0], pixel[1], pixel[2], 255]
    );
    // A neighboring center outside the bridge keeps its underlying water/terrain;
    // the chosen bridge is not blurred into that center's samples.
    assert_eq!(&paint.pixels[index + 4..index + 8], &[0; 4]);
    paint.bridges[0].working = false;
    paint.paint();
    assert_eq!(&paint.pixels[index..index + 4], &[0; 4]);
    assert_eq!(paint.terrain_color(&water, index), [12, 34, 56]);
    paint.bridges[0].working = true;
    paint.paint();
    assert_eq!(&paint.pixels[index..index + 3], &pixel);
}

#[ignore = "requires original game installation"]
#[test]
fn installed_original_bridge_palette_is_read_from_roads_including_landmark() {
    let root = &generals_assets::game_root().unwrap();
    let assets = VirtualAssets::for_zero_hour(
        root.join("GameData/Command and Conquer Generals"),
        root.join("GameData/Command and Conquer Generals Zero Hour"),
    )
    .unwrap();
    let colors = crate::world_data::bridge_radar_colors(&assets).unwrap();
    for name in ["Concrete", "WoodenSectional", "MonumentTrainBridge"] {
        assert_eq!(
            colors[name].map(f32::to_bits),
            [192.0_f32 / 255.0; 3].map(f32::to_bits)
        );
    }
}

#[test]
fn bridge_color_uses_native_repeated_addition_for_each_clipped_neighborhood() {
    // An encoded channel chosen to expose the difference from returning the
    // original channel or replacing repeated addition with multiplication.
    let color = [85.0 / 255.0; 3];
    assert_eq!(pixel_color(color, [0, 0]), [85; 3]);
    assert_eq!(pixel_color(color, [0, 64]), [85; 3]);
    assert_eq!(pixel_color(color, [64, 64]), [84; 3]);
}

fn install_water_and_bridge_scripts(
    layout: &mut generals_sim::skirmish::MapLayout,
    polygons: &[generals_assets::map::PolygonTrigger],
) {
    use generals_sim::skirmish::map_scripts::{Action, Condition, Script};
    let mut actions: Vec<_> = polygons
        .iter()
        .filter(|polygon| polygon.water)
        .map(|polygon| Action::WaterHeight(polygon.name.clone(), -1000.0))
        .collect();
    assert!(!actions.is_empty());
    actions.push(Action::RandomTimer("RadarBridgeDelay".into(), 2, 2));
    layout
        .neutral_objects
        .iter_mut()
        .find(|object| object.name == "MonumentTrainBridge")
        .unwrap()
        .script_name = Some("RadarRefreshBridge".into());
    layout.scripts.push(Script {
        owner: String::new(),
        name: "Custom water lowering".into(),
        active: true,
        one_shot: true,
        difficulty: [true; 3],
        delay_frames: 0,
        subroutine: false,
        group: None,
        conditions: vec![vec![Condition::True]],
        actions,
        false_actions: Vec::new(),
    });
    layout.scripts.push(Script {
        owner: String::new(),
        name: "Delayed radar bridge collapse".into(),
        active: true,
        one_shot: true,
        difficulty: [true; 3],
        delay_frames: 0,
        subroutine: false,
        group: None,
        conditions: vec![vec![Condition::TimerExpired("RadarBridgeDelay".into())]],
        actions: vec![Action::NamedKill("RadarRefreshBridge".into())],
        false_actions: Vec::new(),
    });
}

#[ignore = "requires original game installation"]
#[test]
fn water_revision_preserves_radar_until_native_full_refresh_then_repaints_current_water() {
    let root = generals_assets::game_root().unwrap();
    let assets = crate::content_overlay::assets(&root, None).unwrap();
    let path = "maps/killing fields/killing fields.map";
    let map = generals_assets::map::MapData::parse(&assets.read(path).unwrap().bytes).unwrap();
    let mut fixture = crate::playtest::map_fixture::Fixture::load(&root, path).unwrap();
    install_water_and_bridge_scripts(&mut fixture.layout, &map.triggers);
    let mut radar = Radar::load(&assets, fixture.terrain(), &map.triggers).unwrap();
    let terrain = crate::terrain::Terrain::new(map.heightmap, map.tiles, false, false).unwrap();
    let mut game = fixture.into_simulation().unwrap();
    radar
        .configure_bridges(&assets, &terrain, &game, 0)
        .unwrap();
    let pixels = radar.terrain.clone();
    let bridge = game.named_map_object("RadarRefreshBridge").unwrap();
    assert!(game.entities[bridge].alive());
    let layer = game
        .radar_bridge_at(game.entities[bridge].position)
        .unwrap()
        .0;
    let collapsed = radar
        .bridges
        .bridges
        .iter()
        .find(|span| span.layer == layer)
        .unwrap();
    assert!(!collapsed.pixels.is_empty());
    let mut expected_bridge_pixels = radar.bridges.pixels.clone();
    for &(index, _) in &collapsed.pixels {
        expected_bridge_pixels[index..index + 4].fill(0);
    }
    let average = radar.average_z.to_bits();
    let revision = game.water_revision();
    game.step();
    assert!(game.water_revision() > revision);
    radar.refresh_bridge_terrain(&mut game, 0);
    assert_eq!(
        radar.terrain, pixels,
        "water revision alone must not rebuild radar"
    );
    for _ in 0..10 {
        if !game.entities[bridge].alive() {
            break;
        }
        game.step();
    }
    assert!(!game.entities[bridge].alive());
    let queued = game.tick;
    while game.tick <= queued + 90 {
        radar.refresh_bridge_terrain(&mut game, 0);
        assert_eq!(
            radar.terrain, pixels,
            "native bridge refresh delay must be preserved"
        );
        game.step();
    }
    radar.refresh_bridge_terrain(&mut game, 0);
    assert_ne!(radar.terrain, pixels);
    assert_eq!(radar.average_z.to_bits(), average);
    assert_eq!(radar.bridges.pixels, expected_bridge_pixels);
}

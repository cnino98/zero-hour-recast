use super::*;
use bevy::ecs::system::RunSystemOnce;

#[test]
fn unnamed_wnd_label_uses_text_field_instead_of_earlier_tooltip() {
    let source = "NAME = \"SkirmishGameOptionsMenu.wnd:\";\nTOOLTIPTEXT = \"TOOLTIP:StartingMoney\";\nTEXT = \"GUI:StartingMoney\";";
    assert_eq!(label_key(source), Some("GUI:StartingMoney"));
    assert_eq!(label_key("TOOLTIPTEXT = \"TOOLTIP:StartingMoney\";"), None);
}

#[test]
fn quoted_header_families_reach_wnd_override_without_quotes_or_lost_spaces() {
    let file = content::scan(generals_assets::virtual_assets::Asset {
        path: "data/english/headertemplate.ini".into(),
        origin: "quoted HeaderTemplate regression".into(),
        bytes: b"HeaderTemplate Button\n Font = \"Arial\"\n Point = 12\n Bold = No\nEnd\nHeaderTemplate Title\n Font = \"Times New Roman\" ; family contains spaces\n Point = 20\n Bold = Yes\nEnd\n".to_vec(),
    }).unwrap();
    let headers = headers(&file).unwrap();
    for (header, family, points, bold) in [
        ("Button", "Arial", 12.0_f32, false),
        ("Title", "Times New Roman", 20.0_f32, true),
    ] {
        let block =
            format!("FONT = NAME: \"Fallback\", SIZE: 8, BOLD: 0;\nHEADERTEMPLATE = \"{header}\";");
        let actual = parse(&block, &headers).unwrap();
        assert_eq!(actual.family, family);
        assert_eq!(actual.points.to_bits(), points.to_bits());
        assert_eq!(actual.bold, bold);
        assert!(actual.adjusted);
    }
}

#[test]
fn wnd_header_overrides_family_points_and_weight_but_unknown_header_keeps_font() {
    let headers = BTreeMap::from([(
        "Entry".into(),
        Authored {
            family: "Arial".into(),
            points: 22.0,
            bold: true,
            adjusted: true,
        },
    )]);
    let source =
        "FONT = NAME: \"Times New Roman\", SIZE: 10, BOLD: 0;\nHEADERTEMPLATE = \"Entry\";";
    let font = parse(source, &headers).unwrap();
    assert_eq!(font.family, "Arial");
    assert_eq!(font.points.to_bits(), 22.0_f32.to_bits());
    assert!(font.bold && font.adjusted);
    let explicit = parse(&source.replace("Entry", "Missing"), &headers).unwrap();
    assert_eq!(explicit.family, "Times New Roman");
    assert_eq!(explicit.points.to_bits(), 10.0_f32.to_bits());
    assert!(!explicit.bold && !explicit.adjusted);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/control_bar/font_data/tests/installed_items.rs"
));

#[test]
fn wnd_static_centering_is_parsed_without_affecting_other_gadgets() {
    assert_eq!(
        static_centered("STATICTEXT;\nSTATICTEXTDATA = CENTERED: 0;").unwrap(),
        Some(false)
    );
    assert_eq!(
        static_centered("STATICTEXT;\nSTATICTEXTDATA = CENTERED: 1;").unwrap(),
        Some(true)
    );
    assert_eq!(
        static_centered("PUSHBUTTON;\nSTATICTEXTDATA = CENTERED: 0;").unwrap(),
        None
    );
    assert!(static_centered("STATICTEXT;\nSTATICTEXTDATA = CENTERED: 2;").is_err());
}

#[test]
fn static_text_wrapper_retains_actual_ui_stack_order_above_panel() {
    use crate::playtest_ui::static_text;
    use bevy::ui::{UiPlugin, UiStack, UiSystems};
    let mut app = App::new();
    app.add_plugins(UiPlugin).configure_sets(
        PostUpdate,
        (
            UiSystems::Prepare,
            UiSystems::Propagate,
            UiSystems::Content,
            UiSystems::Layout,
            UiSystems::PostLayout,
        )
            .run_if(|| false),
    );
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    let panel = app.world_mut().spawn((Node::default(), ZIndex(31))).id();
    let label = app
        .world_mut()
        .spawn((
            Node::default(),
            Text::new("Players"),
            ZIndex(34),
            WindowFont {
                points: 14.0,
                face: 0,
                adjusted: true,
                static_centered: Some(false),
                static_wrap_centered: false,
                static_draw: None,
                button_text: None,
            },
        ))
        .id();
    app.world_mut()
        .run_system_once(static_text::prepare)
        .unwrap();
    let wrapper = app.world().get::<ChildOf>(label).unwrap().parent();
    assert_eq!(app.world().get::<ZIndex>(wrapper), Some(&ZIndex(34)));
    assert!(app.world().get::<ZIndex>(label).is_none());
    app.world_mut().run_schedule(PostUpdate);
    let stack = &app.world().resource::<UiStack>().uinodes;
    let panel_index = stack.iter().position(|entity| *entity == panel).unwrap();
    let text_index = stack.iter().position(|entity| *entity == label).unwrap();
    assert!(text_index > panel_index);
    // A separately created static label checks the optional global ordering too.
    let global = app
        .world_mut()
        .spawn((
            Node::default(),
            Text::new("Header"),
            GlobalZIndex(3),
            ZIndex(34),
            WindowFont {
                points: 14.0,
                face: 0,
                adjusted: true,
                static_centered: Some(true),
                static_wrap_centered: false,
                static_draw: None,
                button_text: None,
            },
        ))
        .id();
    app.world_mut()
        .run_system_once(static_text::prepare)
        .unwrap();
    let global_wrapper = app.world().get::<ChildOf>(global).unwrap().parent();
    assert_eq!(
        app.world().get::<GlobalZIndex>(global_wrapper),
        Some(&GlobalZIndex(3))
    );
    assert!(app.world().get::<GlobalZIndex>(global).is_none());
    app.world_mut().run_schedule(PostUpdate);
    let stack = &app.world().resource::<UiStack>().uinodes;
    let panel_index = stack.iter().position(|entity| *entity == panel).unwrap();
    let global_index = stack.iter().position(|entity| *entity == global).unwrap();
    assert!(global_index > panel_index);
}

#[test]
fn static_draw_uses_original_enabled_disabled_and_image_callback_states() {
    let block = "STATICTEXT;
STATUS = ENABLED;
ENABLEDDRAWDATA = IMAGE: NoImage, COLOR: 4 5 6 255, BORDERCOLOR: 47 55 168 255;
DISABLEDDRAWDATA = IMAGE: NoImage, COLOR: 7 8 9 64, BORDERCOLOR: 10 11 12 128;\nTEXTCOLOR = ENABLED: 255 254 252 255, ENABLEDBORDER: 0 0 0 255, DISABLED: 255 255 255 231, DISABLEDBORDER: 0 0 0 255;";
    let enabled = static_draw(block).unwrap().unwrap().colors(None);
    assert_eq!(enabled.background, Color::srgba_u8(4, 5, 6, 255));
    assert_eq!(enabled.border, Color::srgba_u8(47, 55, 168, 255));
    let disabled = static_draw(&block.replace("STATUS = ENABLED", "STATUS = NONE"))
        .unwrap()
        .unwrap()
        .colors(None);
    assert_eq!(disabled.background, Color::srgba_u8(7, 8, 9, 64));
    assert_eq!(disabled.border, Color::srgba_u8(10, 11, 12, 128));
    assert!(
        static_draw(&block.replace("STATUS = ENABLED", "STATUS = ENABLED+IMAGE"))
            .unwrap()
            .is_none()
    );
}

fn static_draw_fixture() -> (App, Entity) {
    use crate::playtest_ui::static_text;
    let mut app = App::new();
    let mut window = Window::default();
    window.resolution.set_scale_factor(2.0);
    app.world_mut().spawn((window, bevy::window::PrimaryWindow));
    let label = app
        .world_mut()
        .spawn((
            Node::default(),
            Text::new("60"),
            Visibility::Inherited,
            crate::playtest_ui::window_geometry::WindowRect(Rect::new(0.0, 0.0, 40.0, 20.0)),
            WindowFont {
                points: 10.0,
                face: 0,
                adjusted: false,
                static_centered: Some(true),
                static_wrap_centered: false,
                button_text: None,
                static_draw: Some(StaticDrawStates {
                    enabled: StaticDraw {
                        background: Color::srgba_u8(4, 5, 6, 255),
                        border: Color::srgba_u8(47, 55, 168, 255),
                        text: Color::WHITE,
                        text_border: Color::BLACK,
                    },
                    disabled: StaticDraw {
                        background: Color::srgba_u8(7, 8, 9, 64),
                        border: Color::srgba_u8(10, 11, 12, 128),
                        text: Color::WHITE,
                        text_border: Color::BLACK,
                    },
                    initially_enabled: true,
                }),
            },
        ))
        .id();
    app.world_mut()
        .run_system_once(static_text::prepare)
        .unwrap();
    (app, label)
}

#[test]
fn static_draw_wrapper_preserves_source_colors_visibility_and_render_pixel_border() {
    use crate::playtest_ui::static_text;
    let (mut app, label) = static_draw_fixture();
    let wrapper = app.world().get::<ChildOf>(label).unwrap().parent();
    let children = app.world().get::<Children>(wrapper).unwrap();
    let decoration = children
        .iter()
        .filter(|child| *child != label)
        .collect::<Vec<_>>();
    assert_eq!(decoration.len(), 2);
    let border = decoration[0];
    let fill = decoration[1];
    assert_eq!(
        app.world().get::<Node>(border).unwrap().border,
        UiRect::all(px(0.5))
    );
    assert_eq!(
        app.world().get::<BorderColor>(border).unwrap(),
        &BorderColor::all(Color::srgba_u8(47, 55, 168, 255))
    );
    assert_eq!(app.world().get::<Node>(fill).unwrap().left, px(0.5));
    assert_eq!(
        app.world().get::<BackgroundColor>(fill).unwrap().0,
        Color::srgba_u8(4, 5, 6, 255)
    );
    app.world_mut()
        .entity_mut(label)
        .insert(static_text::StaticTextEnabled(false));
    app.world_mut()
        .run_system_once(static_text::prepare)
        .unwrap();
    assert_eq!(
        app.world().get::<BackgroundColor>(fill).unwrap().0,
        Color::srgba_u8(7, 8, 9, 64)
    );
    assert_eq!(
        app.world().get::<BorderColor>(border).unwrap(),
        &BorderColor::all(Color::srgba_u8(10, 11, 12, 128))
    );
    app.world_mut()
        .get_mut::<static_text::StaticTextEnabled>(label)
        .unwrap()
        .0 = true;
    app.world_mut()
        .run_system_once(static_text::prepare)
        .unwrap();
    assert_eq!(
        app.world().get::<BackgroundColor>(fill).unwrap().0,
        Color::srgba_u8(4, 5, 6, 255)
    );
    assert_eq!(
        app.world().get::<BorderColor>(border).unwrap(),
        &BorderColor::all(Color::srgba_u8(47, 55, 168, 255))
    );
    *app.world_mut().get_mut::<Visibility>(label).unwrap() = Visibility::Hidden;
    app.world_mut()
        .run_system_once(static_text::prepare)
        .unwrap();
    assert_eq!(
        *app.world().get::<Visibility>(wrapper).unwrap(),
        Visibility::Hidden
    );
}

#[test]
fn pushbutton_captions_keep_authored_enabled_hovered_and_disabled_colors() {
    let block = "PUSHBUTTON;
TEXTCOLOR = ENABLED:255 255 255 255, ENABLEDBORDER:0 0 0 255, DISABLED:62 64 92 255, DISABLEDBORDER:31 32 47 255, HILITE:186 255 12 255, HILITEBORDER:0 2 0 255;";
    assert_eq!(
        button_text(block).unwrap(),
        Some([
            [[255, 255, 255, 255], [0, 0, 0, 255]],
            [[186, 255, 12, 255], [0, 2, 0, 255]],
            [[62, 64, 92, 255], [31, 32, 47, 255]],
        ])
    );
    assert!(
        button_text(&block.replacen("PUSHBUTTON", "STATICTEXT", 1))
            .unwrap()
            .is_none()
    );
    assert!(button_text("PUSHBUTTON;").is_err());
}

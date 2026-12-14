use super::*;
use generals_assets::{content, virtual_assets::Asset};

fn source(text: &str) -> Vec<ContentFile> {
    vec![
        content::scan(Asset {
            path: "reskins.ini".into(),
            origin: "native reskin parent-copy contracts".into(),
            bytes: text.as_bytes().to_vec(),
        })
        .unwrap(),
    ]
}

#[test]
fn arbitrary_reskin_names_keep_parent_gameplay_and_copy_earlier_reskins() {
    let mut files = source(
        "Object Parent\nBuildCost=1400\nDraw=W3DModelDraw BaseDraw\nDefaultConditionState\nModel=Original\nEnd\nEnd\nBody=ActiveBody BodyTag\nMaxHealth=47\nEnd\nGeometry=BOX\nGeometryMajorRadius=3\nFenceWidth=4\nEnd\nObjectReskin First Parent\nDraw=W3DModelDraw FirstDraw\nDefaultConditionState\nModel=FirstMesh\nEnd\nEnd\nGeometryMajorRadius=14\nEnd\nObjectReskin Second First\nGeometryMinorRadius=9\nFenceWidth=7\nFenceXOffset=-2\nEnd\n",
    );
    resolve(&mut files).unwrap();
    let second = definition(&files, "Object", "Second").unwrap();
    assert_eq!(parent(&files, "Second").as_deref(), Some("First"));
    for (field, expected) in [
        ("BuildCost", "1400"),
        ("GeometryMajorRadius", "14"),
        ("GeometryMinorRadius", "9"),
        ("FenceWidth", "7"),
        ("FenceXOffset", "-2"),
    ] {
        assert_eq!(
            super::super::super::text(&second.lines, 0, field).unwrap(),
            expected
        );
    }
    let draw = blocks(&second.lines, 0, "Draw").unwrap();
    assert_eq!(draw.len(), 1);
    assert_eq!(
        super::super::super::text(draw[0], 2, "Model").unwrap(),
        "FirstMesh"
    );
    let body = blocks(&second.lines, 0, "Body").unwrap();
    assert_eq!(
        super::super::super::text(body[0], 1, "MaxHealth").unwrap(),
        "47"
    );
}

#[test]
fn reskin_rejects_gameplay_fields_missing_or_late_parents_and_duplicates() {
    for field in ["BuildCost=1", "KindOf=INFANTRY", "CommandSet=Other"] {
        let mut files = source(&format!(
            "Object Parent\nEnd\nObjectReskin Child Parent\n{field}\nEnd\n"
        ));
        let error = resolve(&mut files).unwrap_err().to_string();
        assert!(error.contains("invalid reskin field"), "{error}");
    }
    for text in [
        "ObjectReskin Child Missing\nEnd\n",
        "ObjectReskin Child Parent\nEnd\nObject Parent\nEnd\n",
        "ObjectReskin Child Child\nEnd\n",
    ] {
        let error = resolve(&mut source(text)).unwrap_err().to_string();
        assert!(error.contains("requires earlier reskin parent"), "{error}");
    }
    let error = resolve(&mut source(
        "Object Parent\nEnd\nObjectReskin Parent Parent\nEnd\n",
    ))
    .unwrap_err()
    .to_string();
    assert!(error.contains("duplicate object definition"));
}

#[test]
fn effective_reskin_draw_ownership_preserves_native_inheritable_modules() {
    let text = "Object DefaultThingTemplate\nEnd\nObject Parent\nInheritableModule\nDraw=W3DModelDraw Retained\nDefaultConditionState\nModel=InheritedMesh\nEnd\nEnd\nEnd\nDraw=W3DModelDraw Replaced\nDefaultConditionState\nModel=OldMesh\nEnd\nEnd\nEnd\nObjectReskin Child Parent\nDraw=W3DModelDraw ChildDraw\nDefaultConditionState\nModel=NewMesh\nEnd\nEnd\nEnd\n";
    let baseline = source(text);
    let metadata = super::super::super::module_metadata::load(&baseline, &[], &["Child"]).unwrap();
    let mut effective = source(text);
    resolve(&mut effective).unwrap();
    super::super::super::module_metadata::reconcile(&mut effective, &baseline, &[], &metadata)
        .unwrap();
    let child = definition(&effective, "Object", "Child").unwrap();
    let draws = blocks(&child.lines, 0, "Draw").unwrap();
    assert_eq!(draws.len(), 2);
    assert_eq!(draws[0][0].tokens[2], "Retained");
    assert_eq!(draws[1][0].tokens[2], "ChildDraw");
    assert_eq!(
        super::super::super::text(draws[0], 2, "Model").unwrap(),
        "InheritedMesh"
    );
    assert_eq!(
        super::super::super::text(draws[1], 2, "Model").unwrap(),
        "NewMesh"
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/reskins/general_tests/installed_tests.rs"
));

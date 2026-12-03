//! Aggregate original-roster parser admission; this does not prove runtime parity.
use super::*;

#[test]
fn repeated_object_creation_list_replaces_earlier_nuggets_in_source_order() {
    let file = |text: &str| {
        content::scan(generals_assets::virtual_assets::Asset {
            path: "objectcreationlist.ini".into(),
            origin: "ObjectCreationListStore replacement contract".into(),
            bytes: text.as_bytes().to_vec(),
        })
        .unwrap()
    };
    let files = [file(concat!(
        "ObjectCreationList Payload\nCreateObject\nObjectNames=Obsolete\nEnd\nEnd\n",
        "ObjectCreationList Payload\nDeliverPayload\nTransport=Bomber\nPayload=CurrentBomb 10\nEnd\nEnd\n",
    ))];
    let list = definition(&files, "ObjectCreationList", "Payload").unwrap();
    assert!(blocks(&list.lines, 0, "CreateObject").unwrap().is_empty());
    let delivery = blocks(&list.lines, 0, "DeliverPayload").unwrap();
    assert_eq!(delivery.len(), 1);
    assert_eq!(
        field(delivery[0], 1, "Payload").unwrap().tokens,
        ["Payload", "CurrentBomb", "10"]
    );
    let overlays = [
        files.into_iter().next().unwrap(),
        file("ObjectCreationList Payload\nCreateObject\nObjectNames=MapPayload\nEnd\nEnd\n"),
    ];
    let list = definition(&overlays, "ObjectCreationList", "Payload").unwrap();
    assert!(blocks(&list.lines, 0, "DeliverPayload").unwrap().is_empty());
    let creation = blocks(&list.lines, 0, "CreateObject").unwrap();
    assert_eq!(text(creation[0], 1, "ObjectNames").unwrap(), "MapPayload");
    let duplicate_object = [file("Object Duplicate\nEnd\nObject Duplicate\nEnd\n")];
    assert!(definition(&duplicate_object, "Object", "Duplicate").is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/admission_tests/installed_tests.rs"
));

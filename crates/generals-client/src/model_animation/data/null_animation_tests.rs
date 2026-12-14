use super::*;
use generals_assets::AssetError;
#[cfg(local_validation)]
use generals_assets::virtual_assets::Asset;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/model_animation/data/null_animation_tests/installed_items.rs"
));

#[test]
fn animation_file_absence_is_distinct_from_io_and_malformed_payloads() {
    use generals_assets::virtual_assets::Layer;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    let root = std::env::temp_dir().join("generals-client-tests");
    fs::create_dir_all(&root).unwrap();
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = root.join(format!("{}-{unique}", std::process::id()));
    fs::create_dir(&path).unwrap();
    fs::create_dir_all(path.join("art/w3d")).unwrap();
    let assets = VirtualAssets::from_layers(vec![Layer::Loose(path.clone())]);
    assert!(load_motion(&assets, "absent.absent").unwrap().is_none());
    fs::write(path.join("art/w3d/bad.w3d"), [0_u8; 3]).unwrap();
    let malformed = load_motion(&assets, "bad.bad");
    assert!(malformed.is_err());
    assert!(assets.read("art/w3d/bad.w3d").is_ok());
    fs::remove_dir_all(&path).unwrap();
    let Err(io) = load_motion(&assets, "absent.absent") else {
        panic!("removed source directory must remain an I/O error");
    };
    assert!(matches!(
        io.downcast_ref::<AssetError>(),
        Some(AssetError::Io(_))
    ));
}

#[cfg(local_validation)]
use super::RenderResources;
#[cfg(local_validation)]
use super::Stream;
#[cfg(local_validation)]
use super::StreamVisual;
#[cfg(local_validation)]
use super::Streams;
#[cfg(local_validation)]
use crate::playtest::Match;
#[cfg(local_validation)]
use crate::render::render_performance::Digest;
#[cfg(local_validation)]
use crate::render::source_material::SourceMaterial;
#[cfg(local_validation)]
use bevy::asset::AssetApp;
#[cfg(local_validation)]
use bevy::asset::AssetPlugin;
#[cfg(local_validation)]
use bevy::prelude::*;
#[cfg(local_validation)]
use std::collections::BTreeMap;

// Previous complete per-frame builder, retained independently to compare all
// mesh bytes against the cached geometry + exact unscrolled-V path.
#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/laser_beam/streams/equivalence/installed_items.rs"
));

#[test]
fn native_draw_keeps_all_authored_beam_layers_and_the_source_outer_to_inner_order() {
    let file = generals_assets::content::scan(generals_assets::virtual_assets::Asset {
        path: "laser.ini".into(), origin: "native W3DLaserDraw regression".into(),
        bytes: b"Object Beam\nDraw=W3DLaserDraw DrawTag\nNumBeams=65tail\nInnerBeamWidth=4\nOuterBeamWidth=12\nInnerColor=R:255 G:255 B:255 A:255\nOuterColor=R:255 G:255 B:255 A:255\nEnd\nEnd\n".to_vec(),
    }).unwrap();
    let draw = crate::skirmish_data::blocks(&file.declarations[0].lines, 0, "Draw").unwrap()[0];
    let beams = super::beam_layers(draw).unwrap();
    assert_eq!(beams.len(), 65);
    assert_eq!(beams[0].width.to_bits(), 12.0_f32.to_bits());
    assert_eq!(beams[64].width.to_bits(), 4.0_f32.to_bits());
    assert!(
        beams
            .iter()
            .all(|beam| beam.color.map(f32::to_bits) == [1.0_f32.to_bits(); 3])
    );
}

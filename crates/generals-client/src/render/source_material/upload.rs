//! Keep invisible material changes on the CPU until a view needs their GPU bindings.
//! Bevy 0.19.1 rebuilds each modified material's uniform buffer and bind group.
//! W3D applies material state when submitting a visible mesh; CPU mapper, lighting
//! and sorted-run inputs must still update even when no GPU upload is needed.
use super::SourceMaterial;
use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp,
        erased_render_asset::{AssetExtractionSystems, ExtractedAssets},
    },
};
use std::collections::{BTreeMap, BTreeSet};

mod bindings;
mod buffers;

#[derive(Resource, Default)]
struct Deferred(BTreeMap<AssetId<SourceMaterial>, SourceMaterial>);

type MaterialVisibility<'w, 's> = Query<
    'w,
    's,
    (
        &'static ViewVisibility,
        &'static MeshMaterial3d<SourceMaterial>,
    ),
    With<Mesh3d>,
>;

pub(super) fn register(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        buffers::register(render);
        render.init_resource::<Deferred>().add_systems(
            ExtractSchedule,
            defer_invisible.after(AssetExtractionSystems),
        );
    }
}

fn defer_invisible(
    mut visible: Extract<MaterialVisibility>,
    mut extracted: ResMut<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>,
    mut deferred: ResMut<Deferred>,
) {
    // ViewVisibility is the union of all active views. SortedSource also
    // publishes its current visibility; actual SortedBatch handles are included.
    let visible: BTreeSet<_> = visible
        .iter_mut()
        .filter_map(|(visible, material)| visible.get().then_some(material.id()))
        .collect();
    for id in &extracted.removed {
        deferred.0.remove(id);
    }
    for (id, _) in &extracted.extracted {
        deferred.0.remove(id);
    }
    for (id, material) in extracted
        .extracted
        .extract_if(.., |(id, _)| !visible.contains(id))
    {
        deferred.0.insert(id, material);
    }
    for id in visible {
        if let Some(material) = deferred.0.remove(&id) {
            extracted.extracted.push((id, material));
            // prepare_erased_assets discards an earlier retry when added holds
            // this ID. Reentry must replace it even without a new asset event.
            extracted.added.insert(id);
            extracted.modified.insert(id);
        }
    }
    for (id, material) in &mut extracted.extracted {
        material.render_asset_id = Some(*id);
    }
    // Preserve removed/added/modified from Bevy, including deferred updates:
    // an invisible update must cancel an older queued preparation retry.
}

#[cfg(test)]
mod tests;

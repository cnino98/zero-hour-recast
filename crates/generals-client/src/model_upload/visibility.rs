//! `WW3D2/mesh.cpp::MeshClass::Render` rejects hidden/out-of-frustum meshes.
//! Preserve current CPU vertices, bounds and sort inputs; delay only GPU work.
use super::{ModelMeshes, Stage};
use bevy::{
    app::SubApp,
    mesh::skinning::SkinnedMesh,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderSystems,
        mesh::RenderMesh,
        render_asset::{ExtractedAssets, prepare_assets},
    },
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Resource, Default)]
struct References {
    visible: BTreeSet<AssetId<Mesh>>,
    skinned: BTreeSet<AssetId<Mesh>>,
}

#[derive(Resource, Default)]
struct Deferred {
    meshes: BTreeMap<AssetId<Mesh>, Mesh>,
    added: BTreeSet<AssetId<Mesh>>,
    modified: BTreeSet<AssetId<Mesh>>,
}

type MeshVisibility<'w, 's> = Query<
    'w,
    's,
    (
        &'static Mesh3d,
        Option<&'static ViewVisibility>,
        Has<SkinnedMesh>,
    ),
>;

pub(super) fn register(render: &mut SubApp) {
    render
        .init_resource::<References>()
        .init_resource::<Deferred>()
        .add_systems(ExtractSchedule, extract_references)
        .add_systems(
            Render,
            (
                defer_invisible.before(Stage::Retain),
                restore_markers
                    .after(Stage::Upload)
                    .before(prepare_assets::<RenderMesh>),
            )
                .in_set(RenderSystems::PrepareAssets),
        );
}

fn extract_references(mut meshes: Extract<MeshVisibility>, mut references: ResMut<References>) {
    references.visible.clear();
    references.skinned.clear();
    // Include unmarked instances sharing a managed mesh, every camera, and
    // sorted-source visibility. Missing visibility conservatively uploads.
    for (mesh, visible, skinned) in meshes.iter_mut() {
        if visible.is_none_or(|visible| visible.get()) {
            references.visible.insert(mesh.id());
        }
        if skinned {
            references.skinned.insert(mesh.id());
        }
    }
}

fn defer_invisible(
    models: Res<ModelMeshes>,
    references: Res<References>,
    extracted: ResMut<ExtractedAssets<RenderMesh>>,
    deferred: ResMut<Deferred>,
) {
    let models = models.into_inner();
    let references = references.into_inner();
    let extracted = extracted.into_inner();
    let deferred = deferred.into_inner();
    debug_assert!(deferred.added.is_empty() && deferred.modified.is_empty());
    for id in &extracted.removed {
        deferred.meshes.remove(id);
    }
    for (id, _) in &extracted.extracted {
        deferred.meshes.remove(id);
    }
    let hidden = |id: &AssetId<Mesh>| {
        models.0.contains(id)
            && !references.visible.contains(id)
            && !references.skinned.contains(id)
    };
    // Keep unsupported deformation on Bevy's ordinary preparation path.
    let removed = &extracted.removed;
    for (id, mesh) in extracted.extracted.extract_if(.., |(id, mesh)| {
        hidden(id) && !mesh.has_morph_targets() && !removed.contains(id)
    }) {
        deferred.meshes.insert(id, mesh);
        // Unlike material preparation, MeshAllocator frees every added or
        // modified ID even when no payload accompanies it. Hide these markers
        // until allocation finishes, then restore them for retry cancellation.
        if extracted.added.remove(&id) {
            deferred.added.insert(id);
        }
        if extracted.modified.remove(&id) {
            deferred.modified.insert(id);
        }
    }
    let ready: Vec<_> = deferred
        .meshes
        .keys()
        .filter(|id| !hidden(id))
        .copied()
        .collect();
    for id in ready {
        let mesh = deferred
            .meshes
            .remove(&id)
            .expect("enumerated deferred mesh");
        extracted.extracted.push((id, mesh));
        extracted.added.insert(id);
        extracted.modified.insert(id);
    }
}

fn restore_markers(
    mut extracted: ResMut<ExtractedAssets<RenderMesh>>,
    mut deferred: ResMut<Deferred>,
) {
    extracted.added.extend(std::mem::take(&mut deferred.added));
    extracted
        .modified
        .extend(std::mem::take(&mut deferred.modified));
}

#[cfg(test)]
mod tests;

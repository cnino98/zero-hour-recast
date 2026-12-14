//! `Get_HAnim` on-demand dependency lookup for raw, compressed and morph clips.
use super::{animation::Clip, read_asset};
use crate::{AssetError, virtual_assets::VirtualAssets};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};

impl Clip {
    /// Resolve an exact native animation name, its `HTree` and morph pose graph.
    /// Cached clones share stateful compressed samplers, as native `HAnim` handles.
    /// # Errors
    /// Retains I/O/format errors; rejects cyclic or excessively deep morph graphs.
    pub fn load_asset(
        assets: &VirtualAssets,
        name: &str,
        cache: &mut BTreeMap<String, Self>,
    ) -> Result<Option<Self>, Box<dyn Error>> {
        load(assets, name, cache, &mut BTreeSet::new())
    }
}

fn load(
    assets: &VirtualAssets,
    name: &str,
    cache: &mut BTreeMap<String, Clip>,
    visiting: &mut BTreeSet<String>,
) -> Result<Option<Clip>, Box<dyn Error>> {
    if let Some(clip) = cache
        .values()
        .find(|clip| clip.name.eq_ignore_ascii_case(name))
    {
        return Ok(Some(clip.clone()));
    }
    let key = name.to_ascii_lowercase();
    if visiting.len() >= 64 || !visiting.insert(key.clone()) {
        return Err("cyclic or excessively deep morph pose graph".into());
    }
    let result = (|| {
        let suffix = name.rsplit('.').next().ok_or("animation name missing")?;
        let asset = match read_asset(assets, suffix) {
            Ok(asset) => asset,
            Err(AssetError::Missing(_)) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let Some(mut clip) = Clip::load(&asset.bytes)? else {
            return Ok(None);
        };
        if !clip.name.eq_ignore_ascii_case(name) {
            return Ok(None);
        }
        clip.bind_hierarchy(&read_asset(assets, &clip.hierarchy)?.bytes)?;
        let mut poses = Vec::new();
        for pose in clip.morph_pose_names() {
            poses.push(
                load(assets, &pose, cache, visiting)?
                    .ok_or_else(|| format!("missing morph pose animation {pose}"))?,
            );
        }
        clip.bind_morph_poses(poses)?;
        cache.insert(name.into(), clip.clone());
        Ok(Some(clip))
    })();
    visiting.remove(&key);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "w3d-morph-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(path.join("art/w3d")).unwrap();
            Self(path)
        }
        fn write(&self, name: &str, bytes: Vec<u8>) {
            fs::write(self.0.join("art/w3d").join(format!("{name}.w3d")), bytes).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    // Hand-authored structural fixtures from w3d_file.h; no original asset bytes.
    fn chunk(id: u32, body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_le_bytes().to_vec();
        let size = u32::try_from(body.len()).unwrap()
            | if matches!(id, 0x100 | 0x200 | 0x2c0 | 0x2c2) {
                0x8000_0000
            } else {
                0
            };
        bytes.extend(size.to_le_bytes());
        bytes.extend(body);
        bytes
    }
    fn header(name: &str, size: usize) -> Vec<u8> {
        let mut header = vec![0; size];
        header[4..4 + name.len()].copy_from_slice(name.as_bytes());
        header[20..23].copy_from_slice(b"RIG");
        header
    }
    fn hierarchy() -> Vec<u8> {
        let mut h = vec![0; 36];
        h[4..7].copy_from_slice(b"RIG");
        h[20..24].copy_from_slice(&2_u32.to_le_bytes());
        let mut pivots = vec![0; 120];
        pivots[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        pivots[56..60].copy_from_slice(&1.0_f32.to_le_bytes());
        pivots[116..120].copy_from_slice(&1.0_f32.to_le_bytes());
        let mut body = chunk(0x101, &h);
        body.extend(chunk(0x102, &pivots));
        chunk(0x100, &body)
    }
    fn raw() -> Vec<u8> {
        let mut h = header("POSE", 44);
        h[..4].copy_from_slice(&0x40001_u32.to_le_bytes());
        h[36..40].copy_from_slice(&2_u32.to_le_bytes());
        h[40..44].copy_from_slice(&30_u32.to_le_bytes());
        let mut channel = [0_u16, 1, 1, 0, 1, 0]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        channel.extend([0.0_f32, 4.0].into_iter().flat_map(f32::to_le_bytes));
        let mut body = chunk(0x201, &h);
        body.extend(chunk(0x202, &channel));
        chunk(0x200, &body)
    }
    fn morph(name: &str, pose: &str) -> Vec<u8> {
        let mut h = header(name, 48);
        h[36..40].copy_from_slice(&3_u32.to_le_bytes());
        h[40..44].copy_from_slice(&12.5_f32.to_le_bytes());
        h[44..48].copy_from_slice(&1_u32.to_le_bytes());
        let mut body = chunk(0x2c1, &h);
        let mut channel = chunk(0x2c3, &[pose.as_bytes(), &[0]].concat());
        channel.extend(chunk(
            0x2c4,
            &[0_u32, 0, 2, 1]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>(),
        ));
        body.extend(chunk(0x2c2, &channel));
        chunk(0x2c0, &body)
    }
    #[test]
    fn custom_morph_resolves_pose_files_and_default_pivot_routing_with_fractional_rate() {
        let fixture = Fixture::new();
        fixture.write("rig", hierarchy());
        fixture.write("pose", raw());
        fixture.write("morph", morph("MORPH", "RIG.POSE"));
        let assets = VirtualAssets::from_layers(vec![crate::virtual_assets::Layer::Loose(
            fixture.0.clone(),
        )]);
        let mut cache = BTreeMap::new();
        let clip = Clip::load_asset(&assets, "RIG.MORPH", &mut cache)
            .unwrap()
            .unwrap();
        assert_eq!(cache.len(), 2);
        assert_eq!(clip.frame_rate.to_bits(), 12.5_f32.to_bits());
        assert_eq!(
            clip.sample(1, 0.5).0.map(f32::to_bits),
            [1.0_f32, 0.0, 0.0].map(f32::to_bits)
        );
        assert_eq!(
            clip.sample(1, 1.0).0.map(f32::to_bits),
            [2.0_f32, 0.0, 0.0].map(f32::to_bits)
        );
        assert_eq!(
            clip.sample(1, 2.0).0.map(f32::to_bits),
            [4.0_f32, 0.0, 0.0].map(f32::to_bits)
        );
        assert!(
            Clip::load_asset(&assets, "rig.morph", &mut cache)
                .unwrap()
                .is_some()
        );
        assert_eq!(cache.len(), 2);
        assert!(
            Clip::load_asset(&assets, "RIG.MISSING", &mut cache)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn custom_morph_missing_pose_and_cycles_fail_without_placeholder_motion() {
        let fixture = Fixture::new();
        fixture.write("rig", hierarchy());
        fixture.write("a", morph("A", "RIG.B"));
        let assets = VirtualAssets::from_layers(vec![crate::virtual_assets::Layer::Loose(
            fixture.0.clone(),
        )]);
        assert!(
            Clip::load_asset(&assets, "RIG.A", &mut BTreeMap::new())
                .err()
                .unwrap()
                .to_string()
                .contains("missing morph pose")
        );
        fixture.write("b", morph("B", "RIG.A"));
        assert!(
            Clip::load_asset(&assets, "RIG.A", &mut BTreeMap::new())
                .err()
                .unwrap()
                .to_string()
                .contains("cyclic")
        );
    }
}

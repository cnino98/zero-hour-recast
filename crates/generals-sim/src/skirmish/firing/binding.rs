//! Native Weapon retains its template pointer independently of the firing Object.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct WeaponBinding {
    pub type_index: usize,
    pub weapon_index: usize,
    pub weapon_slot: usize,
}

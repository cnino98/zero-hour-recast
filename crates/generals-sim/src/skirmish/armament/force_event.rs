//! Drain the exact Entity-only `PhysicsBehavior::applyForce` event after its caller.
#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct PhysicsControl {
    pub(in crate::skirmish) turning: bool,
    pub(in crate::skirmish) wheel_turning: i8,
    pub(in crate::skirmish) wheel_acceleration: [f32; 2],
    pub(in crate::skirmish) airborne_friction: bool,
    /// Adapter event from applyForce to the registered Physics wake handle.
    pub(in crate::skirmish) force_wake: bool,
}

impl PhysicsControl {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            turning: false,
            wheel_turning: 0,
            wheel_acceleration: [0.0; 2],
            airborne_friction: false,
            force_wake: false,
        }
    }
}

impl crate::skirmish::Skirmish {
    pub(in crate::skirmish) fn drain_ai_physics_force_wake(&mut self, id: usize) {
        if std::mem::take(&mut self.entities[id].physics_control.force_wake) {
            self.wake_family_update(id, "PhysicsBehavior", 0, 1);
        }
    }
}

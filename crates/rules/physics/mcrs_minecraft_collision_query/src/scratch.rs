use crate::PushRow;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::Collider;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scratch {
    pub(crate) colliders: Vec<Collider>,
    pub(crate) step_colliders: Vec<Collider>,
    pub entities: Vec<Aabb>,
    pub(crate) lines: Vec<f64>,
    pub(crate) candidates: Vec<f32>,
    pub neighbours: Vec<PushRow>,
    pub ranked: Vec<PushRow>,
}

impl Scratch {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

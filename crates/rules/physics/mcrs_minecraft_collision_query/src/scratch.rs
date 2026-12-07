use crate::EntityCollider;
use crate::GridRow;
use mcrs_minecraft_collision_shape::Collider;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scratch {
    pub(crate) colliders: Vec<Collider>,
    pub(crate) step_colliders: Vec<Collider>,
    pub entities: Vec<EntityCollider>,
    pub(crate) lines: Vec<f64>,
    pub(crate) candidates: Vec<f32>,
    pub neighbours: Vec<GridRow>,
    pub ranked: Vec<GridRow>,
}

impl Scratch {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

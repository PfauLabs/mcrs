use bevy_ecs::query::QueryData;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Body;

#[derive(QueryData)]
pub(crate) struct Place {
    transform: Option<&'static Transform>,
    body: Option<&'static Body>,
}

impl PlaceItem<'_, '_> {
    pub(crate) fn position(&self) -> Option<DVec3> {
        self.transform
            .map(|transform| transform.translation)
            .or_else(|| self.body.map(|body| body.state().position))
    }
}

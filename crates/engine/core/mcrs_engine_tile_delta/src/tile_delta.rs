use crate::entity_event::SubjectEvent;
use mcrs_minecraft_entity_key::TileKey;

#[derive(Clone, Debug, PartialEq)]
pub struct TileDelta<D> {
    pub tile: TileKey,
    pub events: Vec<SubjectEvent<D>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileDeltas<D> {
    pub tick: u64,
    pub tiles: Vec<TileDelta<D>>,
}

impl<D> Default for TileDeltas<D> {
    fn default() -> Self {
        Self {
            tick: 0,
            tiles: Vec::new(),
        }
    }
}

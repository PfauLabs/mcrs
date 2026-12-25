use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::TileKey;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TileRadius {
    pub x: u16,
    pub y: u16,
    pub z: u16,
}

impl TileRadius {
    #[must_use]
    pub const fn new(x: u16, y: u16, z: u16) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct View {
    pub center: TileKey,
    pub radius: TileRadius,
    pub subject: Option<EntityId>,
}

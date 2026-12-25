use std::ops::RangeInclusive;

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

impl View {
    #[must_use]
    pub fn contains(&self, tile: TileKey) -> bool {
        within(self.center.x, tile.x, self.radius.x)
            && within(self.center.y, tile.y, self.radius.y)
            && within(self.center.z, tile.z, self.radius.z)
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = RangeInclusive<TileKey>> + use<> {
        let center = self.center;
        let radius = self.radius;
        let depth = i32::from(radius.z);
        let first = center.z.saturating_sub(depth);
        let last = center.z.saturating_add(depth);
        span(center.x, radius.x).flat_map(move |x| {
            span(center.y, radius.y)
                .map(move |y| TileKey::new(x, y, first)..=TileKey::new(x, y, last))
        })
    }
}

fn within(center: i32, value: i32, radius: u16) -> bool {
    (i64::from(value) - i64::from(center)).abs() <= i64::from(radius)
}

fn span(center: i32, radius: u16) -> impl Iterator<Item = i32> + use<> {
    let radius = i32::from(radius);
    center.saturating_sub(radius)..=center.saturating_add(radius)
}

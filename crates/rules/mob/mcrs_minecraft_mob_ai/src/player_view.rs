use crate::PlayerRow;
use glam::DVec3;

pub trait PlayerView {
    fn players(&self) -> impl Iterator<Item = PlayerRow>;

    fn qualified_within(&self, position: DVec3, reach: f64) -> bool {
        self.players().any(|player| {
            player.is_qualified() && player.position.distance_squared(position) < reach * reach
        })
    }
}

impl PlayerView for [PlayerRow] {
    fn players(&self) -> impl Iterator<Item = PlayerRow> {
        self.iter().copied()
    }
}

use crate::PlayerRow;

pub trait PlayerRows {
    fn players(&self) -> impl Iterator<Item = PlayerRow>;
}

impl PlayerRows for [PlayerRow] {
    fn players(&self) -> impl Iterator<Item = PlayerRow> {
        self.iter().copied()
    }
}

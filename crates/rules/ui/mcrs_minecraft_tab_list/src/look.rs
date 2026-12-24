use mcrs_minecraft_game_mode::GameMode;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SkinId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowLatency {
    Fixed(i32),
    MeasuredOf(Uuid),
}

impl Default for RowLatency {
    fn default() -> Self {
        Self::Fixed(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub name: Option<TextId>,
    pub skin: Option<SkinId>,
    pub latency: RowLatency,
    pub game_mode: GameMode,
    pub hat: bool,
}

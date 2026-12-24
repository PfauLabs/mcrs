use mcrs_minecraft_game_mode::GameMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SkinId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub name: Option<TextId>,
    pub skin: Option<SkinId>,
    pub latency: i32,
    pub game_mode: GameMode,
    pub hat: bool,
}

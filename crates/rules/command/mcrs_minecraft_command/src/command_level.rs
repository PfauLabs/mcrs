#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommandLevel {
    #[default]
    All,
    Moderators,
    Gamemasters,
    Admins,
    Owners,
}

impl From<u8> for CommandLevel {
    fn from(id: u8) -> Self {
        match id {
            0 => CommandLevel::All,
            1 => CommandLevel::Moderators,
            2 => CommandLevel::Gamemasters,
            3 => CommandLevel::Admins,
            _ => CommandLevel::Owners,
        }
    }
}

impl CommandLevel {
    pub fn can_use_selectors(self) -> bool {
        self >= CommandLevel::Gamemasters
    }
}

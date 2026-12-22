use core::fmt;

use mcrs_minecraft_wire::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Encode, Decode, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Peaceful,
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
    ];

    #[must_use]
    pub const fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Difficulty::Peaceful),
            1 => Some(Difficulty::Easy),
            2 => Some(Difficulty::Normal),
            3 => Some(Difficulty::Hard),
            _ => None,
        }
    }

    #[must_use]
    pub fn from_name_or_id(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|difficulty| difficulty.name() == text)
            .or_else(|| match text.as_bytes() {
                [digit @ b'0'..=b'3'] => Self::from_id(i32::from(digit - b'0')),
                _ => None,
            })
    }

    #[must_use]
    pub const fn id(self) -> i32 {
        self as i32
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Difficulty::Peaceful => "peaceful",
            Difficulty::Easy => "easy",
            Difficulty::Normal => "normal",
            Difficulty::Hard => "hard",
        }
    }

    #[must_use]
    pub const fn translation_key(self) -> &'static str {
        match self {
            Difficulty::Peaceful => "options.difficulty.peaceful",
            Difficulty::Easy => "options.difficulty.easy",
            Difficulty::Normal => "options.difficulty.normal",
            Difficulty::Hard => "options.difficulty.hard",
        }
    }
}

impl fmt::Display for Difficulty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifficultyEdit {
    Set(Difficulty),
    Request(Difficulty),
    Lock,
    Unlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[serde(from = "SavedDifficulty")]
pub struct WorldDifficulty {
    difficulty: Difficulty,
    hardcore: bool,
    locked: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedDifficulty {
    difficulty: Difficulty,
    hardcore: bool,
    locked: bool,
}

impl From<SavedDifficulty> for WorldDifficulty {
    fn from(saved: SavedDifficulty) -> Self {
        Self {
            difficulty: resolve(saved.hardcore, saved.difficulty),
            hardcore: saved.hardcore,
            locked: saved.locked,
        }
    }
}

impl Default for WorldDifficulty {
    fn default() -> Self {
        Self::new(Difficulty::Normal)
    }
}

impl WorldDifficulty {
    pub const HARDCORE: Self = Self {
        difficulty: Difficulty::Hard,
        hardcore: true,
        locked: false,
    };

    #[must_use]
    pub const fn new(difficulty: Difficulty) -> Self {
        Self {
            difficulty,
            hardcore: false,
            locked: false,
        }
    }

    #[must_use]
    pub const fn difficulty(self) -> Difficulty {
        self.difficulty
    }

    #[must_use]
    pub const fn locked(self) -> bool {
        self.locked
    }

    #[must_use]
    pub fn apply(self, edit: DifficultyEdit) -> Option<Self> {
        match edit {
            DifficultyEdit::Request(_) if self.locked => None,
            DifficultyEdit::Set(requested) | DifficultyEdit::Request(requested) => Some(Self {
                difficulty: resolve(self.hardcore, requested),
                ..self
            }),
            DifficultyEdit::Lock => Some(Self {
                locked: true,
                ..self
            }),
            DifficultyEdit::Unlock => Some(Self {
                locked: false,
                ..self
            }),
        }
    }
}

const fn resolve(hardcore: bool, requested: Difficulty) -> Difficulty {
    if hardcore {
        Difficulty::Hard
    } else {
        requested
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locked(settings: WorldDifficulty) -> WorldDifficulty {
        settings.apply(DifficultyEdit::Lock).unwrap()
    }

    #[test]
    fn an_edit_follows_the_lock_and_the_hardcore_flag() {
        let open = WorldDifficulty::default();
        let normal_locked = locked(open);
        let hardcore = WorldDifficulty::HARDCORE;
        for (base, edit, expected) in [
            (
                open,
                DifficultyEdit::Request(Difficulty::Easy),
                Some(WorldDifficulty::new(Difficulty::Easy)),
            ),
            (
                normal_locked,
                DifficultyEdit::Request(Difficulty::Easy),
                None,
            ),
            (
                normal_locked,
                DifficultyEdit::Set(Difficulty::Peaceful),
                Some(locked(WorldDifficulty::new(Difficulty::Peaceful))),
            ),
            (normal_locked, DifficultyEdit::Unlock, Some(open)),
            (open, DifficultyEdit::Set(Difficulty::Normal), Some(open)),
            (
                open,
                DifficultyEdit::Request(Difficulty::Normal),
                Some(open),
            ),
            (
                hardcore,
                DifficultyEdit::Set(Difficulty::Peaceful),
                Some(hardcore),
            ),
            (
                hardcore,
                DifficultyEdit::Request(Difficulty::Easy),
                Some(hardcore),
            ),
        ] {
            assert_eq!(base.apply(edit), expected, "{edit:?} on {base:?}");
        }
    }

    #[test]
    fn a_hardcore_world_is_hard_whatever_its_save_holds() {
        let saved = SavedDifficulty {
            difficulty: Difficulty::Peaceful,
            hardcore: true,
            locked: true,
        };
        assert_eq!(
            WorldDifficulty::from(saved),
            locked(WorldDifficulty::HARDCORE)
        );
    }

    #[test]
    fn a_setting_names_a_difficulty_by_its_name_or_its_id() {
        for (text, expected) in [
            ("hard", Some(Difficulty::Hard)),
            ("0", Some(Difficulty::Peaceful)),
            ("4", None),
            ("Hard", None),
            ("+1", None),
            ("01", None),
            ("-0", None),
        ] {
            assert_eq!(Difficulty::from_name_or_id(text), expected, "{text}");
        }
    }
}

use core::fmt;
use core::str::FromStr;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownDifficulty;

impl fmt::Display for UnknownDifficulty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown difficulty")
    }
}

impl core::error::Error for UnknownDifficulty {}

impl FromStr for Difficulty {
    type Err = UnknownDifficulty;

    fn from_str(text: &str) -> Result<Self, UnknownDifficulty> {
        Self::ALL
            .into_iter()
            .find(|difficulty| difficulty.name() == text)
            .or_else(|| text.parse().ok().and_then(Self::from_id))
            .ok_or(UnknownDifficulty)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifficultyEdit {
    Set(Difficulty),
    Request(Difficulty),
    Lock(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedDifficulty", into = "SavedDifficulty")]
pub struct DifficultySettings {
    difficulty: Difficulty,
    hardcore: bool,
    locked: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedDifficulty {
    difficulty: Difficulty,
    hardcore: bool,
    locked: bool,
}

impl From<SavedDifficulty> for DifficultySettings {
    fn from(saved: SavedDifficulty) -> Self {
        let settings = Self {
            difficulty: saved.difficulty,
            hardcore: saved.hardcore,
            locked: saved.locked,
        };
        Self {
            difficulty: settings.resolve(saved.difficulty),
            ..settings
        }
    }
}

impl From<DifficultySettings> for SavedDifficulty {
    fn from(settings: DifficultySettings) -> Self {
        Self {
            difficulty: settings.difficulty,
            hardcore: settings.hardcore,
            locked: settings.locked,
        }
    }
}

impl Default for DifficultySettings {
    fn default() -> Self {
        Self::new(Difficulty::Normal)
    }
}

impl DifficultySettings {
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
    pub const fn hardcore(self) -> bool {
        self.hardcore
    }

    #[must_use]
    pub const fn locked(self) -> bool {
        self.locked
    }

    #[must_use]
    pub const fn resolve(self, requested: Difficulty) -> Difficulty {
        if self.hardcore {
            Difficulty::Hard
        } else {
            requested
        }
    }

    #[must_use]
    pub const fn apply(self, edit: DifficultyEdit) -> Option<Self> {
        match edit {
            DifficultyEdit::Request(_) if self.locked => None,
            DifficultyEdit::Set(requested) | DifficultyEdit::Request(requested) => Some(Self {
                difficulty: self.resolve(requested),
                ..self
            }),
            DifficultyEdit::Lock(locked) => Some(Self { locked, ..self }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locked(settings: DifficultySettings) -> DifficultySettings {
        settings.apply(DifficultyEdit::Lock(true)).unwrap()
    }

    #[test]
    fn an_edit_follows_the_lock_and_the_hardcore_flag() {
        let open = DifficultySettings::default();
        let normal_locked = locked(open);
        let hardcore = DifficultySettings::HARDCORE;
        for (base, edit, expected) in [
            (
                open,
                DifficultyEdit::Request(Difficulty::Easy),
                Some(DifficultySettings::new(Difficulty::Easy)),
            ),
            (
                normal_locked,
                DifficultyEdit::Request(Difficulty::Easy),
                None,
            ),
            (
                normal_locked,
                DifficultyEdit::Set(Difficulty::Peaceful),
                Some(locked(DifficultySettings::new(Difficulty::Peaceful))),
            ),
            (normal_locked, DifficultyEdit::Lock(false), Some(open)),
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
            DifficultySettings::from(saved),
            locked(DifficultySettings::HARDCORE)
        );
    }

    #[test]
    fn a_setting_names_a_difficulty_by_its_name_or_its_id() {
        for (text, expected) in [
            ("hard", Ok(Difficulty::Hard)),
            ("0", Ok(Difficulty::Peaceful)),
            ("4", Err(UnknownDifficulty)),
            ("Hard", Err(UnknownDifficulty)),
        ] {
            assert_eq!(text.parse::<Difficulty>(), expected, "{text}");
        }
    }
}

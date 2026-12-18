use core::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundCategory {
    Master,
    Music,
    Records,
    Weather,
    Blocks,
    Hostile,
    Neutral,
    Players,
    Ambient,
}

impl SoundCategory {
    pub const ALL: [Self; 9] = [
        Self::Master,
        Self::Music,
        Self::Records,
        Self::Weather,
        Self::Blocks,
        Self::Hostile,
        Self::Neutral,
        Self::Players,
        Self::Ambient,
    ];

    #[must_use]
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Master => "soundCategory.master",
            Self::Music => "soundCategory.music",
            Self::Records => "soundCategory.record",
            Self::Weather => "soundCategory.weather",
            Self::Blocks => "soundCategory.block",
            Self::Hostile => "soundCategory.hostile",
            Self::Neutral => "soundCategory.neutral",
            Self::Players => "soundCategory.player",
            Self::Ambient => "soundCategory.ambient",
        }
    }

    #[must_use]
    pub const fn field_name(self) -> &'static str {
        match self {
            Self::Master => "master",
            Self::Music => "music",
            Self::Records => "records",
            Self::Weather => "weather",
            Self::Blocks => "blocks",
            Self::Hostile => "hostile",
            Self::Neutral => "neutral",
            Self::Players => "players",
            Self::Ambient => "ambient",
        }
    }
}

impl fmt::Display for SoundCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.field_name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SoundVolumes {
    pub master: f32,
    pub music: f32,
    pub records: f32,
    pub weather: f32,
    pub blocks: f32,
    pub hostile: f32,
    pub neutral: f32,
    pub players: f32,
    pub ambient: f32,
}

impl Default for SoundVolumes {
    fn default() -> Self {
        Self {
            master: 1.0,
            music: 1.0,
            records: 1.0,
            weather: 1.0,
            blocks: 1.0,
            hostile: 1.0,
            neutral: 1.0,
            players: 1.0,
            ambient: 1.0,
        }
    }
}

impl SoundVolumes {
    #[must_use]
    pub const fn get(self, category: SoundCategory) -> f32 {
        match category {
            SoundCategory::Master => self.master,
            SoundCategory::Music => self.music,
            SoundCategory::Records => self.records,
            SoundCategory::Weather => self.weather,
            SoundCategory::Blocks => self.blocks,
            SoundCategory::Hostile => self.hostile,
            SoundCategory::Neutral => self.neutral,
            SoundCategory::Players => self.players,
            SoundCategory::Ambient => self.ambient,
        }
    }

    pub fn set(&mut self, category: SoundCategory, value: f32) {
        match category {
            SoundCategory::Master => self.master = value,
            SoundCategory::Music => self.music = value,
            SoundCategory::Records => self.records = value,
            SoundCategory::Weather => self.weather = value,
            SoundCategory::Blocks => self.blocks = value,
            SoundCategory::Hostile => self.hostile = value,
            SoundCategory::Neutral => self.neutral = value,
            SoundCategory::Players => self.players = value,
            SoundCategory::Ambient => self.ambient = value,
        }
    }

    #[must_use]
    pub fn entries(self) -> [(SoundCategory, f32); 9] {
        SoundCategory::ALL.map(|category| (category, self.get(category)))
    }
}

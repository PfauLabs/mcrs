use mcrs_minecraft_codec::NonNegativeInt;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_value_provider::IntProvider;
use serde::{Deserialize, Serialize};

macro_rules! mob_categories {
    ($($category:ident => $name:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum MobCategory {
            $($category),*
        }

        impl MobCategory {
            pub const ALL: &[MobCategory] = &[$(MobCategory::$category),*];

            #[must_use]
            pub const fn name(self) -> &'static str {
                match self {
                    $(MobCategory::$category => $name),*
                }
            }
        }
    };
}

mob_categories! {
    Monster => "monster",
    Creature => "creature",
    Ambient => "ambient",
    Axolotls => "axolotls",
    UndergroundWaterCreature => "underground_water_creature",
    WaterCreature => "water_creature",
    WaterAmbient => "water_ambient",
    Misc => "misc",
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnerData {
    #[serde(rename = "type")]
    pub entity: ResourceLocationBuf,
    pub count: IntProvider,
    pub weight: NonNegativeInt,
}

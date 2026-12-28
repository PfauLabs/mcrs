use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::by_type::by_type;
use crate::entity_type_table::ALLOWED_IN_PEACEFUL;

#[macro_export]
macro_rules! for_each_entity_kind {
    ($callback:ident) => {
        $callback! {
            mobs {
                Pig
                Cow
                Sheep
                Chicken
                Cat
                Wolf
                Frog
                Mooshroom
                PolarBear
                Villager
                IronGolem
                ZombifiedPiglin
                Warden
                Zombie
                Husk
                Drowned
                Skeleton
                Stray
                Spider
                CaveSpider
                Creeper
            }
            living {
                Player
                ArmorStand
            }
            blockers {
                FallingBlock
                Tnt
            }
            displays {
                TextDisplay
                BlockDisplay
                ItemDisplay
            }
            others {
                Item
                ExperienceOrb
                Interaction
                ItemFrame
                GlowItemFrame
            }
        }
    };
}

#[must_use]
pub const fn has_kind(entity_type: EntityType) -> bool {
    macro_rules! is_listed {
        ($($group:ident { $($name:ident)+ })+) => {
            matches!(entity_type, $($(EntityType::$name)|+)|+)
        };
    }
    for_each_entity_kind!(is_listed)
}

#[must_use]
pub const fn is_allowed_in_peaceful(entity_type: EntityType) -> bool {
    matches!(by_type(&ALLOWED_IN_PEACEFUL, entity_type), Some(true))
}

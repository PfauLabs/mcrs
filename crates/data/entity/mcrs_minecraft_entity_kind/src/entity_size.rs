use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::age_scale::AgeScale;
use crate::by_type::by_type;
use crate::entity_type_table::SIZES;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntitySize {
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
}

impl EntitySize {
    #[must_use]
    pub const fn new(width: f32, height: f32, eye_height: f32) -> Self {
        Self {
            width,
            height,
            eye_height,
        }
    }

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match by_type(&SIZES, entity_type) {
            Some([width, height, eye_height]) => Self::new(width, height, eye_height),
            None => Self::new(0.0, 0.0, 0.0),
        }
    }

    #[must_use]
    pub const fn baby_of(entity_type: EntityType) -> Self {
        let adult = Self::of(entity_type);
        let scaled = adult.scaled(AgeScale::of(entity_type).0);
        match entity_type {
            EntityType::Pig => Self::new(0.45, 0.45, 0.40625),
            EntityType::Squid | EntityType::GlowSquid => Self::new(0.5, 0.5, 0.37),
            EntityType::Cow | EntityType::Mooshroom => Self::new(0.45, 0.7, 0.69),
            EntityType::Sheep => Self::new(0.45, 0.65, 0.65625),
            EntityType::Chicken => Self::new(0.3, 0.4, 0.28125),
            EntityType::Goat => Self::new(0.45, 0.65, 0.59375),
            EntityType::Wolf => Self::new(0.3, 0.425, 0.34375),
            EntityType::Ocelot | EntityType::Cat => Self::new(0.3, 0.35, 0.34375),
            EntityType::PolarBear => Self::new(0.7, 0.7, 0.34375),
            EntityType::Axolotl => Self::new(0.375, 0.21, 0.09375),
            EntityType::Hoglin | EntityType::Zoglin => Self::new(0.75, 0.85, 0.625),
            EntityType::Strider => Self::new(0.45, 0.85, 0.4375),
            EntityType::Rabbit => Self::new(0.24, 0.4, 0.39),
            EntityType::Villager => Self::new(0.49, 0.98, 0.63),
            EntityType::Zombie | EntityType::Drowned | EntityType::Frostbite => {
                Self::new(0.49, 0.98, 0.775)
            }
            EntityType::Husk => Self::new(0.49, 0.98, 0.825),
            EntityType::ZombifiedPiglin | EntityType::Piglin => Self::new(0.49, 0.98, 0.78),
            EntityType::ZombieVillager => Self::new(0.49, 0.98, 0.67),
            EntityType::Camel | EntityType::CamelHusk => Self::new(0.95, 1.4, 1.38),
            EntityType::Horse | EntityType::ZombieHorse | EntityType::SkeletonHorse => {
                adult.scaled(0.7)
            }
            EntityType::Fox => adult.scaled(0.6).with_eye_height(0.34375),
            EntityType::Panda => scaled.with_eye_height(0.28125),
            EntityType::Dolphin => scaled.with_eye_height(0.09375),
            EntityType::HappyGhast => scaled.with_eye_height(0.46875),
            EntityType::Armadillo => scaled.with_eye_height(0.21875),
            EntityType::ArmorStand => scaled.with_eye_height(0.9875),
            _ => scaled,
        }
    }

    const fn scaled(self, factor: f32) -> Self {
        Self::new(
            self.width * factor,
            self.height * factor,
            self.eye_height * factor,
        )
    }

    const fn with_eye_height(self, eye_height: f32) -> Self {
        Self { eye_height, ..self }
    }
}

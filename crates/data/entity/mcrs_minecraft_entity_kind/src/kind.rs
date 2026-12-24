use bevy_ecs::component::Component;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::baby_scale::BabyScale;
use crate::client_motion::ClientMotion;
use crate::entity_size::EntitySize;
use crate::fire_immune::FireImmune;
use crate::life::{HeadLimits, LivingKind, Tame};
use crate::tracking::{TrackingRange, TracksVelocity, UpdateInterval};
use crate::walk_target_factor::WalkTargetFactor;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display;

macro_rules! kind {
    ($name:ident: living $(, $($require:tt)+)?) => {
        kind!($name:
            BabyScale = BabyScale::of(EntityType::$name),
            WalkTargetFactor = WalkTargetFactor::of(EntityType::$name),
            LivingKind
            $(, $($require)+)?
        );
    };
    ($name:ident $(: $($require:tt)+)?) => {
        #[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
        #[require(
            EntityType = EntityType::$name,
            EntitySize = EntitySize::of(EntityType::$name),
            TrackingRange = TrackingRange::of(EntityType::$name),
            UpdateInterval = UpdateInterval::of(EntityType::$name),
            TracksVelocity = TracksVelocity::of(EntityType::$name),
            ClientMotion = ClientMotion::of(EntityType::$name),
            FireImmune = FireImmune::of(EntityType::$name),
            $($($require)+)?
        )]
        pub struct $name;
    };
}

kind!(Pig: living, HeadLimits);
kind!(Cow: living, HeadLimits);
kind!(Sheep: living, HeadLimits);
kind!(Chicken: living, HeadLimits);
kind!(Cat: living, HeadLimits, Tame);
kind!(Wolf: living, HeadLimits, Tame);
kind!(ZombifiedPiglin: living, HeadLimits);
kind!(Warden: living, HeadLimits);
kind!(Frog: living, HeadLimits = HeadLimits::FROG);
kind!(Zombie: living, HeadLimits);
kind!(Husk: living, HeadLimits);
kind!(Drowned: living, HeadLimits);
kind!(Skeleton: living, HeadLimits);
kind!(Stray: living, HeadLimits);
kind!(Spider: living, HeadLimits);
kind!(CaveSpider: living, HeadLimits);
kind!(Creeper: living, HeadLimits);
kind!(Mooshroom: living, HeadLimits);
kind!(PolarBear: living, HeadLimits);
kind!(Villager: living, HeadLimits);
kind!(IronGolem: living, HeadLimits);
kind!(Player: living);
kind!(Item);
kind!(FallingBlock);
kind!(Tnt);
kind!(ExperienceOrb);
kind!(TextDisplay: Display);
kind!(BlockDisplay: Display);
kind!(ItemDisplay: Display);
kind!(Interaction);
kind!(ItemFrame);
kind!(GlowItemFrame);
kind!(ArmorStand: living);

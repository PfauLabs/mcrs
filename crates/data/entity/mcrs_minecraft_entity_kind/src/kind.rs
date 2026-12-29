use bevy_ecs::component::Component;
use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::blocks_placement::BlocksPlacement;
use crate::client_motion::ClientMotion;
use crate::fire_immune::FireImmune;
use crate::has_kind::for_each_entity_kind;
use crate::head_limits::HeadLimits;
use crate::tracking::{TrackingRange, TracksVelocity, UpdateInterval};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display;

macro_rules! kind {
    (mobs $name:ident) => {
        kind!($name:
            HeadLimits = HeadLimits::of(EntityType::$name).unwrap_or_default(),
            BlocksPlacement,
        );
    };
    (living $name:ident) => {
        kind!($name: BlocksPlacement,);
    };
    (blockers $name:ident) => {
        kind!($name: BlocksPlacement,);
    };
    (displays $name:ident) => {
        kind!($name: Display,);
    };
    (others $name:ident) => {
        kind!($name:);
    };
    ($name:ident: $($require:tt)*) => {
        #[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
        #[require(
            EntityType = EntityType::$name,
            TrackingRange = TrackingRange::of(EntityType::$name),
            UpdateInterval = UpdateInterval::of(EntityType::$name),
            TracksVelocity = TracksVelocity::of(EntityType::$name),
            ClientMotion = ClientMotion::of(EntityType::$name),
            FireImmune = FireImmune::of(EntityType::$name),
            $($require)*
        )]
        pub struct $name;
    };
}

macro_rules! kinds {
    ($($group:ident { $($name:ident)+ })+) => {
        $($(kind!($group $name);)+)+
    };
}

for_each_entity_kind!(kinds);

pub fn insert_kind(mut entity: EntityCommands, entity_type: EntityType) {
    macro_rules! insert {
        ($($group:ident { $($name:ident)+ })+) => {
            match entity_type {
                $($(EntityType::$name => entity.insert($name),)+)+
                _ => return,
            }
        };
    }
    for_each_entity_kind!(insert);
}

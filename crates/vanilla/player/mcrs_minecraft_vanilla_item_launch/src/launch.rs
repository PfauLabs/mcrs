use crate::Owner;
use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid, KeyedStream};
use mcrs_minecraft_item_entity::{
    Cause, HandVelocity, ItemEntity, Start, block_form, default_form, hand_form,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub source: BirthSource,
    pub form: Form,
    pub values: ItemEntity,
    pub owner: Option<Owner>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Hand {
        feet: DVec3,
        eye_height: f32,
        velocity: HandVelocity,
    },
    Default(DVec3),
    Block(DVec3),
    Fixed(Start),
}

impl Form {
    #[must_use]
    pub fn start(self, stream: &KeyedStream) -> Start {
        match self {
            Self::Hand {
                feet,
                eye_height,
                velocity,
            } => hand_form(feet, eye_height, velocity, stream),
            Self::Default(point) => default_form(point, stream),
            Self::Block(block) => block_form(block, stream),
            Self::Fixed(start) => start,
        }
    }

    #[must_use]
    pub fn position(self) -> DVec3 {
        self.start(&KeyedStream::new(&EntityUuid::from_u128(0), 0))
            .position
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Launching {
    pub source: BirthSource,
    pub form: Form,
    pub sequence: u64,
}

pub fn hand_launch(transform: Transform, eye_height: f32, source: u128, cause: Cause) -> Launch {
    Launch {
        source: BirthSource::Entity(EntityUuid::from_u128(source)),
        form: Form::Hand {
            feet: transform.translation,
            eye_height,
            velocity: HandVelocity::Look {
                yaw: transform.rotation.yaw(),
                pitch: transform.rotation.pitch(),
            },
        },
        values: ItemEntity::with_pickup_delay(cause.pickup_delay()),
        owner: None,
    }
}

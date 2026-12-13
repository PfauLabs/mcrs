use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::prelude::Commands;
use bytes::Bytes;
use mcrs_minecraft_protocol::packets::table::{Row, Visit};
use mcrs_minecraft_protocol::{Decode, Packet};
use std::marker::PhantomData;
#[cfg(not(target_family = "wasm"))]
use std::time::Instant;
use tracing::error;
#[cfg(target_family = "wasm")]
use web_time::Instant;

#[derive(EntityEvent)]
pub struct Received<R: Row> {
    pub entity: Entity,
    data: Bytes,
    arrival: Option<Instant>,
    row: PhantomData<fn() -> R>,
}

impl<R: Row> Received<R> {
    pub fn new(entity: Entity, data: Bytes) -> Self {
        Self {
            entity,
            data,
            arrival: None,
            row: PhantomData,
        }
    }

    pub fn arrived(entity: Entity, data: Bytes, arrival: Instant) -> Self {
        Self {
            arrival: Some(arrival),
            ..Self::new(entity, data)
        }
    }

    pub fn arrival(&self) -> Option<Instant> {
        self.arrival
    }

    pub fn data(&self) -> &Bytes {
        &self.data
    }

    pub fn packet(&self) -> Option<R::Packet<'_>> {
        let mut r = &self.data[..];
        match R::Packet::decode(&mut r) {
            Ok(packet) if r.is_empty() => Some(packet),
            Ok(_) => {
                error!("{}: {} bytes left over", R::Packet::NAME, r.len());
                None
            }
            Err(fault) => {
                error!("{}: {fault:#}", R::Packet::NAME);
                None
            }
        }
    }
}

impl<R: Row> std::fmt::Debug for Received<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Received")
            .field("entity", &self.entity)
            .field("row", &R::Packet::NAME)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
pub struct Trigger {
    name: &'static str,
    raise: fn(&mut Commands, Entity, Bytes, Option<Instant>),
}

impl Trigger {
    pub fn of<R: Row>() -> Self {
        Self {
            name: R::Packet::NAME,
            raise: |commands, entity, data, arrival| {
                commands.trigger(Received::<R> {
                    entity,
                    data,
                    arrival,
                    row: PhantomData,
                });
            },
        }
    }

    pub fn raise(self, mut commands: Commands, entity: Entity, data: Bytes) {
        (self.raise)(&mut commands, entity, data, None);
    }

    pub fn raise_arrived(
        self,
        mut commands: Commands,
        entity: Entity,
        data: Bytes,
        arrival: Instant,
    ) {
        (self.raise)(&mut commands, entity, data, Some(arrival));
    }
}

impl std::fmt::Debug for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Trigger").field(&self.name).finish()
    }
}

pub struct Triggers;

impl Visit for Triggers {
    type Output = Trigger;

    fn row<R: Row>(&mut self) -> Trigger {
        Trigger::of::<R>()
    }
}

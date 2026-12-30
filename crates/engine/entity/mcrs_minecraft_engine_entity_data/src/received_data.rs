use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};

pub type ReadEntry = fn(&MetaDataValue<'_>, &mut ReceivedEntity<'_>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceivedTarget {
    Own,
    Other,
}

pub struct ReceivedEntity<'a> {
    target: ReceivedTarget,
    commands: EntityCommands<'a>,
}

impl<'a> ReceivedEntity<'a> {
    #[must_use]
    pub fn new(target: ReceivedTarget, commands: EntityCommands<'a>) -> Self {
        Self { target, commands }
    }

    #[must_use]
    pub fn target(&self) -> ReceivedTarget {
        self.target
    }

    pub fn set<C: Component + Default + PartialEq>(&mut self, value: C) {
        self.commands
            .queue_silenced(move |mut entity: EntityWorldMut| {
                let differs = match entity.get::<C>() {
                    Some(held) => *held != value,
                    None => value != C::default(),
                };
                if differs {
                    entity.insert(value);
                }
            });
    }

    pub fn insert<C: Component + PartialEq>(&mut self, value: C) {
        self.commands
            .queue_silenced(move |mut entity: EntityWorldMut| {
                if entity.get::<C>() != Some(&value) {
                    entity.insert(value);
                }
            });
    }

    pub fn update<C: Component + Copy + PartialEq>(
        &mut self,
        change: impl FnOnce(&mut C) + Send + 'static,
    ) {
        self.commands
            .queue_silenced(move |mut entity: EntityWorldMut| {
                let Some(&held) = entity.get::<C>() else {
                    return;
                };
                let mut next = held;
                change(&mut next);
                if next != held {
                    entity.insert(next);
                }
            });
    }
}

#[derive(Clone, Copy, Debug)]
struct ReceivedRow {
    index: u8,
    read: ReadEntry,
}

#[derive(Resource, Debug, Default)]
pub struct ReceivedData {
    kinds: Vec<Vec<ReceivedRow>>,
}

impl ReceivedData {
    pub(crate) fn bind(&mut self, entity_type: EntityType, index: u8, read: ReadEntry) {
        let at = entity_type.id().index();
        if self.kinds.len() <= at {
            self.kinds.resize_with(at + 1, Vec::new);
        }
        if let Some(rows) = self.kinds.get_mut(at) {
            rows.push(ReceivedRow { index, read });
        }
    }

    pub fn receive<'a>(
        &self,
        entity_type: EntityType,
        entries: impl IntoIterator<Item = &'a MetadataEntry<'a>>,
        entity: &mut ReceivedEntity<'_>,
    ) {
        let Some(rows) = self.kinds.get(entity_type.id().index()) else {
            return;
        };
        for entry in entries {
            for row in rows.iter().filter(|row| row.index == entry.index) {
                (row.read)(&entry.value, entity);
            }
        }
    }
}

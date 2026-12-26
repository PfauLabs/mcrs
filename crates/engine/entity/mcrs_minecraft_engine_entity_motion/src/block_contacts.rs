use core::fmt;
use core::ops::Range;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::state_at;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use crate::pass_queue::PassQueue;
use crate::pass_queue::QueueList;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockTouch {
    Step,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchedBlock {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub touch: BlockTouch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlockContact {
    pub entity: Entity,
    pub key: EntityUuid,
    pub path: MovePath,
    pub fluid: FluidContact,
    blocks: Range<usize>,
}

#[derive(Default)]
pub(crate) struct ContactList {
    entries: Vec<BlockContact>,
    blocks: Vec<TouchedBlock>,
}

impl QueueList for ContactList {
    fn len(&self) -> usize {
        self.entries.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactBody {
    pub entity: Entity,
    pub key: EntityUuid,
    pub path: MovePath,
    pub fluid: FluidContact,
}

impl ContactList {
    pub(crate) fn push<W: CollisionWorld>(
        &mut self,
        world: &W,
        body: ContactBody,
        actions: &[BlockAction],
    ) {
        let touched = |at: BlockPos, touch: BlockTouch| TouchedBlock {
            at,
            state: state_at(world, at),
            touch,
        };
        let start = self.blocks.len();
        self.blocks
            .extend(actions.iter().filter_map(|action| match *action {
                BlockAction::Step(at) => Some(touched(at, BlockTouch::Step)),
                BlockAction::Inside(at) => Some(touched(at, BlockTouch::Inside)),
                BlockAction::Fall { .. } | BlockAction::Bounce(_) => None,
            }));
        let ContactBody {
            entity,
            key,
            path,
            fluid,
        } = body;
        self.entries.push(BlockContact {
            entity,
            key,
            path,
            fluid,
            blocks: start..self.blocks.len(),
        });
    }
}

#[derive(Resource, Default)]
pub struct BlockContacts {
    queues: PassQueue<ContactList>,
    sorted: Vec<BlockContact>,
    blocks: Vec<TouchedBlock>,
}

impl BlockContacts {
    #[must_use]
    pub fn entries(&self) -> &[BlockContact] {
        &self.sorted
    }

    #[must_use]
    pub fn of(&self, key: &EntityUuid) -> Option<&BlockContact> {
        let index = self
            .sorted
            .binary_search_by_key(key, |contact| contact.key)
            .ok()?;
        self.sorted.get(index)
    }

    #[must_use]
    pub fn blocks(&self, contact: &BlockContact) -> &[TouchedBlock] {
        self.blocks.get(contact.blocks.clone()).unwrap_or_default()
    }

    pub fn record<W: CollisionWorld>(
        &mut self,
        world: &W,
        body: ContactBody,
        actions: &[BlockAction],
    ) {
        self.queues.scope(|list| list.push(world, body, actions));
        self.queues.recount();
    }

    pub(crate) fn queues(&self) -> &PassQueue<ContactList> {
        &self.queues
    }

    pub(crate) fn recount(&mut self) {
        self.queues.recount();
    }

    fn collect(&mut self) {
        let Self {
            queues,
            sorted,
            blocks,
        } = self;
        sorted.clear();
        blocks.clear();
        for list in queues.drain_lists() {
            let base = blocks.len();
            blocks.append(&mut list.blocks);
            sorted.extend(list.entries.drain(..).map(|entry| BlockContact {
                blocks: entry.blocks.start + base..entry.blocks.end + base,
                ..entry
            }));
        }
        sorted.sort_unstable_by_key(|contact| contact.key);
    }
}

impl fmt::Debug for BlockContacts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BlockContacts")
            .field("sorted", &self.sorted)
            .field("blocks", &self.blocks)
            .finish_non_exhaustive()
    }
}

pub(crate) fn contacts_pending(contacts: Option<Res<BlockContacts>>) -> bool {
    contacts.is_some_and(|contacts| !contacts.sorted.is_empty() || !contacts.queues.is_empty())
}

pub(crate) fn collect_block_contacts(mut contacts: ResMut<BlockContacts>) {
    contacts.collect();
}

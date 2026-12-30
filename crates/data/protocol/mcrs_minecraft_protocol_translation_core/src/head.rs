use glam::DVec3;
use mcrs_minecraft_protocol::{Decode, VarInt};
use uuid::Uuid;

use crate::translate_error::{MALFORMED, TranslateError};

pub const UUID_BYTES: usize = size_of::<Uuid>();
pub const POSITION_BYTES: usize = size_of::<DVec3>();
pub const KNOCKBACK_BYTES: usize = size_of::<DVec3>();
pub const EXPLOSION_CENTER_BYTES: usize = size_of::<DVec3>();
pub const EXPLOSION_SIZE_BYTES: usize = size_of::<f32>() + size_of::<i32>();
pub const EXPLOSION_HEAD_BYTES: usize = EXPLOSION_CENTER_BYTES + EXPLOSION_SIZE_BYTES;

pub struct EntityHead<'a> {
    pub entity: i32,
    pub kind: u32,
    pub rest: &'a [u8],
}

impl<'a> EntityHead<'a> {
    pub fn read(body: &'a [u8]) -> Result<Self, TranslateError> {
        let mut input = body;
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        input = input.get(UUID_BYTES..).ok_or(MALFORMED)?;
        let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        Ok(Self {
            entity,
            kind: u32::try_from(kind).map_err(|_| MALFORMED)?,
            rest: input,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackedEntities(Vec<(i32, u32)>);

impl TrackedEntities {
    #[must_use]
    pub fn get(&self, entity: i32) -> Option<u32> {
        let (_, kind) = self.0.get(self.place(entity).ok()?)?;
        Some(*kind)
    }

    #[must_use]
    pub fn contains(&self, entity: i32) -> bool {
        self.place(entity).is_ok()
    }

    pub fn insert(&mut self, entity: i32, kind: u32) {
        match self.place(entity) {
            Ok(at) => {
                if let Some(row) = self.0.get_mut(at) {
                    row.1 = kind;
                }
            }
            Err(at) => {
                let mut held = (entity, kind);
                for row in self.0.iter_mut().skip(at) {
                    core::mem::swap(row, &mut held);
                }
                self.0.push(held);
            }
        }
    }

    pub(crate) fn remove(&mut self, entity: i32) {
        self.0.retain(|(tracked, _)| *tracked != entity);
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    fn place(&self, entity: i32) -> Result<usize, usize> {
        self.0.binary_search_by_key(&entity, |(entity, _)| *entity)
    }
}

const RECENT_ENTITIES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Added {
    entity: i32,
    kind: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecentEntities([Option<Added>; RECENT_ENTITIES]);

impl RecentEntities {
    pub fn add(&mut self, head: &EntityHead<'_>) {
        self.0.rotate_right(1);
        self.0[0] = Some(Added {
            entity: head.entity,
            kind: head.kind,
        });
    }

    #[must_use]
    pub fn entity_type(&self, entity: i32) -> Option<u32> {
        let mut added = self.0.iter().flatten();
        added
            .find(|added| added.entity == entity)
            .map(|added| added.kind)
    }

    #[must_use]
    pub fn last_type(&self) -> Option<u32> {
        self.0[0].map(|added| added.kind)
    }
}

pub fn removed_entities(body: &[u8]) -> Result<impl Iterator<Item = i32> + '_, TranslateError> {
    let mut input = body;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let count = usize::try_from(count).map_err(|_| MALFORMED)?;
    let mut entities = input;
    for _ in 0..count {
        VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    Ok((0..count).filter_map(move |_| VarInt::decode(&mut entities).ok().map(|entity| entity.0)))
}

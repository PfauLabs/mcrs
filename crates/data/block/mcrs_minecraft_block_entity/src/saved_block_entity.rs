use std::fmt;

use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_compound};
use mcrs_voxel::BlockPos;

use crate::client_data::{client_form, with_client_values};
use crate::{JigsawFront, TypedBlockEntity, apply_load_defaults};

const AXES: [&str; 3] = ["x", "y", "z"];

#[derive(Clone, Debug, PartialEq)]
pub struct SavedBlockEntity {
    saved: NbtCompound,
    modelled: bool,
    client: Option<Box<NbtCompound>>,
}

#[derive(Debug)]
pub struct Undecodable {
    pub error: Error,
    pub kept: SavedBlockEntity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoLootTable;

impl fmt::Display for NoLootTable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("this block entity cannot take a loot table")
    }
}

impl std::error::Error for NoLootTable {}

impl SavedBlockEntity {
    pub fn read(
        mut compound: NbtCompound,
        front: impl FnOnce(Option<BlockPos>) -> JigsawFront,
    ) -> Result<Self, Box<Undecodable>> {
        for axis in AXES {
            let at = compound.get(axis).map(|tag| from_tag::<i32>(tag.clone()));
            if let Some(Ok(at)) = at {
                compound.put_int(axis, at);
            }
        }
        let Some(kind) = compound.get_string("id").and_then(BlockEntityType::read) else {
            return Ok(Self::opaque(compound));
        };
        let front = front(position_in(&compound));
        if TypedBlockEntity::kind_of(kind.as_static_str()).is_none() {
            apply_load_defaults(kind, &mut compound, front);
            return Ok(Self::opaque(compound));
        }
        let mut loaded = compound.clone();
        apply_load_defaults(kind, &mut loaded, front);
        let mut entry = Self {
            saved: loaded,
            modelled: true,
            client: None,
        };
        let unread = entry.filter_for_client();
        let decode = |saved: &NbtCompound| {
            TypedBlockEntity::from_compound(saved).and_then(|_| check_loot(kind, &compound))
        };
        let error = match (decode(&entry.saved), unread) {
            (Ok(()), None) => return Ok(entry),
            (Ok(()), Some(key)) => {
                let error = Error::SerdeError(format!("`{key}` has a value that does not read"));
                return Err(Box::new(Undecodable { error, kept: entry }));
            }
            (Err(error), _) => error,
        };
        let sent_decodes = entry
            .client
            .as_deref()
            .is_some_and(|client| decode(&with_client_values(kind, &entry.saved, client)).is_ok());
        Err(Box::new(Undecodable {
            error,
            kept: if sent_decodes {
                entry
            } else {
                Self::opaque(compound)
            },
        }))
    }

    pub fn from_typed(typed: TypedBlockEntity) -> Result<Self, Error> {
        Ok(Self::modelled(to_nbt_compound(&typed)?))
    }

    fn modelled(saved: NbtCompound) -> Self {
        Self {
            saved,
            modelled: true,
            client: None,
        }
        .filtered()
    }

    fn opaque(saved: NbtCompound) -> Self {
        Self {
            saved,
            modelled: false,
            client: None,
        }
        .filtered()
    }

    fn filtered(mut self) -> Self {
        self.filter_for_client();
        self
    }

    fn filter_for_client(&mut self) -> Option<&'static str> {
        let form = self.kind().map(|kind| client_form(kind, &self.saved))?;
        self.client = form.differs;
        form.unread
    }

    pub fn set_position(&mut self, pos: BlockPos) {
        for (axis, at) in AXES.into_iter().zip([pos.x, pos.y, pos.z]) {
            self.saved.put_int(axis, at);
        }
    }

    pub fn set_loot(&mut self, table: String, seed: i64) -> Result<(), NoLootTable> {
        let stacks = match self.kind().filter(|_| self.modelled) {
            Some(BlockEntityType::BrushableBlock) => None,
            kind => Some(kind.and_then(stacks_key).ok_or(NoLootTable)?),
        };
        self.saved.put_string("LootTable", table);
        if seed != 0 {
            self.saved.put_long("LootTableSeed", seed);
        }
        self.saved.child_tags.retain(|(key, _)| {
            Some(key.as_str()) != stacks && (seed != 0 || key != "LootTableSeed")
        });
        self.filter_for_client();
        Ok(())
    }

    pub fn set_loot_seed(&mut self, seed: i64) {
        let Some(table) = self.saved.get_string("LootTable").map(str::to_owned) else {
            return;
        };
        if self.set_loot(table, seed).is_err() {
            self.saved.put_long("LootTableSeed", seed);
            self.filter_for_client();
        }
    }

    pub fn is_opaque(&self) -> bool {
        !self.modelled
    }

    pub fn saved(&self) -> &NbtCompound {
        &self.saved
    }

    pub fn client_saved(&self) -> &NbtCompound {
        self.client.as_deref().unwrap_or(&self.saved)
    }

    pub fn saved_with_components(&self) -> NbtCompound {
        let mut data = self.saved.clone();
        if data.get("components").is_none() {
            data.put_component("components", NbtCompound::new());
        }
        data
    }

    pub fn kind(&self) -> Option<BlockEntityType> {
        self.saved.get_string("id").and_then(BlockEntityType::read)
    }

    pub fn position(&self) -> Option<BlockPos> {
        position_in(&self.saved)
    }
}

fn stacks_key(kind: BlockEntityType) -> Option<&'static str> {
    match kind {
        BlockEntityType::Chest
        | BlockEntityType::TrappedChest
        | BlockEntityType::Barrel
        | BlockEntityType::Dispenser
        | BlockEntityType::Hopper => Some("Items"),
        BlockEntityType::DecoratedPot => Some("item"),
        _ => None,
    }
}

fn check_loot(kind: BlockEntityType, compound: &NbtCompound) -> Result<(), Error> {
    let Some(stacks) = stacks_key(kind) else {
        return Ok(());
    };
    let reason = if compound.get("LootTable").is_some() {
        let held = match compound.get(stacks) {
            Some(NbtTag::List(list)) => !list.is_empty(),
            other => other.is_some(),
        };
        held.then_some("it has both `LootTable` and stacks")
    } else {
        compound
            .get("LootTableSeed")
            .map(|_| "it has `LootTableSeed` and no `LootTable`")
    };
    reason.map_or(Ok(()), |reason| Err(Error::SerdeError(reason.to_owned())))
}

fn position_in(compound: &NbtCompound) -> Option<BlockPos> {
    let [x, y, z] = AXES.map(|axis| compound.get_int(axis));
    Some(BlockPos::new(x?, y?, z?))
}

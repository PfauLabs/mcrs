use std::fmt;

use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_compound};
use mcrs_voxel::BlockPos;

use crate::client_data::{
    Loot, TrialSpawnerPhase, apply_load_defaults, client_form, is_loot_container, is_modelled,
    loot_of, sent_data, with_client_values,
};
use crate::{ContainerData, JigsawFront, TypedBlockEntity};

const AXES: [&str; 3] = ["x", "y", "z"];

#[derive(Clone, Debug, PartialEq)]
pub enum SavedBlockEntity {
    Modelled(ModelledBlockEntity),
    Kept(NbtCompound),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelledBlockEntity {
    kind: BlockEntityType,
    saved: NbtCompound,
    client: Option<Box<NbtCompound>>,
}

#[derive(Debug)]
pub struct Loaded {
    pub entity: SavedBlockEntity,
    pub fault: Option<Error>,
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
    ) -> Loaded {
        for axis in AXES {
            let at = compound.get(axis).map(|tag| from_tag::<i32>(tag.clone()));
            if let Some(Ok(at)) = at {
                compound.put_int(axis, at);
            }
        }
        let kind = compound.get_string("id").and_then(BlockEntityType::read);
        let Some(kind) = kind.filter(|kind| is_modelled(*kind)) else {
            return Loaded {
                entity: Self::Kept(compound),
                fault: None,
            };
        };
        let mut loaded = compound.clone();
        apply_load_defaults(kind, &mut loaded, front(position_in(&compound)));
        let (entry, unread) = ModelledBlockEntity::new(kind, loaded);
        match entry
            .check_nested()
            .and_then(|()| check_loot(kind, &compound))
        {
            Ok(()) => Loaded {
                entity: Self::Modelled(entry),
                fault: unread.map(|key| {
                    Error::SerdeError(format!("`{key}` has a value that does not read"))
                }),
            },
            Err(error) => Loaded {
                entity: Self::Kept(compound),
                fault: Some(error),
            },
        }
    }

    pub fn from_typed(typed: TypedBlockEntity) -> Result<Self, Error> {
        let (entry, _) = ModelledBlockEntity::new(typed.kind(), to_nbt_compound(&typed)?);
        Ok(Self::Modelled(entry))
    }

    pub fn modelled(&self) -> Option<&ModelledBlockEntity> {
        match self {
            Self::Modelled(entry) => Some(entry),
            Self::Kept(_) => None,
        }
    }

    pub fn modelled_mut(&mut self) -> Option<&mut ModelledBlockEntity> {
        match self {
            Self::Modelled(entry) => Some(entry),
            Self::Kept(_) => None,
        }
    }

    pub fn is_opaque(&self) -> bool {
        matches!(self, Self::Kept(_))
    }

    pub fn fault_outcome(&self) -> &'static str {
        match self {
            Self::Modelled(_) => "one value of it did not read and was skipped",
            Self::Kept(_) => "it is kept as it was saved",
        }
    }

    pub fn saved(&self) -> &NbtCompound {
        match self {
            Self::Modelled(entry) => &entry.saved,
            Self::Kept(saved) => saved,
        }
    }

    pub fn set_position(&mut self, pos: BlockPos) {
        let saved = self.unsent_mut();
        for (axis, at) in AXES.into_iter().zip([pos.x, pos.y, pos.z]) {
            saved.put_int(axis, at);
        }
    }

    pub fn set_loot_seed(&mut self, seed: i64) {
        if self.saved().get_string("LootTable").is_some() {
            put_loot_seed(self.unsent_mut(), seed);
        }
    }

    fn unsent_mut(&mut self) -> &mut NbtCompound {
        match self {
            Self::Modelled(entry) => &mut entry.saved,
            Self::Kept(saved) => saved,
        }
    }

    pub fn holds_loot(&self) -> bool {
        self.kind().is_some_and(is_loot_container)
    }

    pub fn saved_with_components(&self) -> NbtCompound {
        let mut data = self.saved().clone();
        if data.get("components").is_none() {
            data.put_component("components", NbtCompound::new());
        }
        data
    }

    pub fn kind(&self) -> Option<BlockEntityType> {
        match self {
            Self::Modelled(entry) => Some(entry.kind),
            Self::Kept(saved) => saved.get_string("id").and_then(BlockEntityType::read),
        }
    }

    pub fn position(&self) -> Option<BlockPos> {
        position_in(self.saved())
    }
}

impl ModelledBlockEntity {
    fn new(kind: BlockEntityType, mut saved: NbtCompound) -> (Self, Option<&'static str>) {
        saved.child_tags.shrink_to_fit();
        let mut entry = Self {
            kind,
            saved,
            client: None,
        };
        let unread = entry.rebuild_client();
        (entry, unread)
    }

    fn rebuild_client(&mut self) -> Option<&'static str> {
        let form = client_form(self.kind, &self.saved);
        self.client = form.differs;
        form.unread
    }

    fn edit(&mut self, change: impl FnOnce(&mut NbtCompound)) {
        change(&mut self.saved);
        self.rebuild_client();
    }

    fn check_nested(&self) -> Result<(), Error> {
        let typed = TypedBlockEntity::KINDS.contains(&self.kind);
        if !typed && !matches!(loot_of(self.kind), Loot::Stacks("Items")) {
            return Ok(());
        }
        let sent = self
            .client
            .as_deref()
            .map(|client| with_client_values(self.kind, &self.saved, client));
        let sent = sent.as_ref().unwrap_or(&self.saved);
        if typed {
            TypedBlockEntity::from_compound(sent).map(drop)
        } else {
            from_tag::<ContainerData>(NbtTag::Compound(sent.clone())).map(drop)
        }
    }

    pub fn kind(&self) -> BlockEntityType {
        self.kind
    }

    pub fn position(&self) -> Option<BlockPos> {
        position_in(&self.saved)
    }

    pub fn set_loot(&mut self, table: String, seed: i64) -> Result<(), NoLootTable> {
        let stacks = match loot_of(self.kind) {
            Loot::Never => return Err(NoLootTable),
            Loot::Table => None,
            Loot::Stacks(key) => Some(key),
        };
        self.edit(|saved| {
            saved.put_string("LootTable", table);
            put_loot_seed(saved, seed);
            saved
                .child_tags
                .retain(|(key, _)| Some(key.as_str()) != stacks);
        });
        Ok(())
    }

    #[must_use]
    pub fn client_data(&self, phase: TrialSpawnerPhase) -> NbtCompound {
        let loaded = self.client.as_deref().unwrap_or(&self.saved);
        sent_data(self.kind, loaded, phase)
    }
}

fn put_loot_seed(saved: &mut NbtCompound, seed: i64) {
    if seed != 0 {
        saved.put_long("LootTableSeed", seed);
    } else {
        saved.child_tags.retain(|(key, _)| key != "LootTableSeed");
    }
}

fn check_loot(kind: BlockEntityType, compound: &NbtCompound) -> Result<(), Error> {
    let Loot::Stacks(stacks) = loot_of(kind) else {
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

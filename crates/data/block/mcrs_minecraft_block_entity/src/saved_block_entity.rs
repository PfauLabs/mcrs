use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_voxel::BlockPos;

use crate::{JigsawFront, TypedBlockEntity, apply_load_defaults};

#[derive(Clone, Debug, PartialEq)]
pub struct SavedBlockEntity {
    saved: NbtCompound,
    view: View,
}

#[derive(Clone, Debug, PartialEq)]
enum View {
    Opaque,
    Released,
    Typed(Box<TypedBlockEntity>),
}

#[derive(Debug)]
pub struct Undecodable {
    pub error: Error,
    pub kept: SavedBlockEntity,
}

impl SavedBlockEntity {
    pub fn read(mut compound: NbtCompound, front: JigsawFront) -> Result<Self, Box<Undecodable>> {
        let Some(kind) = compound.get_string("id").and_then(BlockEntityType::read) else {
            return Ok(Self::opaque(compound));
        };
        if TypedBlockEntity::kind_of(kind.as_static_str()).is_none() {
            apply_load_defaults(kind, &mut compound, front);
            return Ok(Self::opaque(compound));
        }
        let mut loaded = compound.clone();
        apply_load_defaults(kind, &mut loaded, front);
        match TypedBlockEntity::from_compound(&loaded) {
            Ok(typed) => Ok(Self {
                saved: loaded,
                view: View::Typed(Box::new(typed)),
            }),
            Err(error) => Err(Box::new(Undecodable {
                error,
                kept: Self::opaque(compound),
            })),
        }
    }

    pub fn from_typed(typed: TypedBlockEntity) -> Result<Self, Error> {
        Ok(Self {
            saved: to_nbt_compound(&typed)?,
            view: View::Typed(Box::new(typed)),
        })
    }

    fn opaque(saved: NbtCompound) -> Self {
        Self {
            saved,
            view: View::Opaque,
        }
    }

    pub fn change(&mut self, change: impl FnOnce(&mut TypedBlockEntity)) -> Result<(), Error> {
        let before = match &self.view {
            View::Opaque => return Ok(()),
            View::Released => TypedBlockEntity::from_compound(&self.saved)?,
            View::Typed(typed) => (**typed).clone(),
        };
        let mut after = before.clone();
        change(&mut after);
        carry_over(
            &mut self.saved,
            &to_nbt_compound(&before)?,
            &to_nbt_compound(&after)?,
        );
        if let View::Typed(typed) = &mut self.view {
            **typed = after;
        }
        Ok(())
    }

    pub fn release(&mut self) {
        if matches!(self.view, View::Typed(_)) {
            self.view = View::Released;
        }
    }

    pub fn is_opaque(&self) -> bool {
        matches!(self.view, View::Opaque)
    }

    pub fn typed(&self) -> Option<&TypedBlockEntity> {
        match &self.view {
            View::Typed(typed) => Some(typed),
            View::Opaque | View::Released => None,
        }
    }

    pub fn saved(&self) -> &NbtCompound {
        &self.saved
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
        Some(BlockPos::new(
            self.saved.get_int("x")?,
            self.saved.get_int("y")?,
            self.saved.get_int("z")?,
        ))
    }
}

fn carry_over(saved: &mut NbtCompound, before: &NbtCompound, after: &NbtCompound) {
    saved
        .child_tags
        .retain(|(key, _)| before.get(key).is_none() || after.get(key).is_some());
    for (key, new) in &after.child_tags {
        let old = before.get(key);
        if old == Some(new) {
            continue;
        }
        let held = saved
            .child_tags
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, tag)| tag);
        match (held, old, new) {
            (Some(NbtTag::Compound(held)), Some(NbtTag::Compound(old)), NbtTag::Compound(new)) => {
                carry_over(held, old, new);
            }
            (Some(NbtTag::List(held)), Some(NbtTag::List(old)), NbtTag::List(new))
                if held.len() == old.len() =>
            {
                *held = new
                    .iter()
                    .map(|entry| {
                        old.iter()
                            .position(|unchanged| unchanged == entry)
                            .and_then(|index| held.get(index))
                            .unwrap_or(entry)
                            .clone()
                    })
                    .collect();
            }
            _ => saved.put(key, new.clone()),
        }
    }
}

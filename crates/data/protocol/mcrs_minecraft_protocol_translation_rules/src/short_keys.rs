use alloc::string::{String, ToString};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::chunk::{NAME, apply_short_block_rules};
use crate::text::NbtRules;

pub const BLOCK_STATE_FIELDS: [&str; 6] = [
    "BlockState",
    "block_state",
    "carriedBlockState",
    "inBlockState",
    "DisplayState",
    "blockState",
];

const COUNT: &str = "count";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Entity,
    SpawnData,
    Potential,
    Item,
    ItemHolder,
    State,
    Sherds,
    Other,
}

impl Position {
    fn of_field(self, name: &str) -> Self {
        match (self, name) {
            (Self::ItemHolder | Self::Sherds, _) | (_, "Item" | "item" | "FireworksItem") => {
                Self::Item
            }
            (Self::Entity, "Passengers") | (Self::SpawnData, "entity") | (_, "entity_data") => {
                Self::Entity
            }
            (Self::Potential, "data") | (_, "SpawnData" | "spawn_data") => Self::SpawnData,
            (_, "SpawnPotentials" | "spawn_potentials") => Self::Potential,
            (_, "equipment") => Self::ItemHolder,
            (_, "sherds") => Self::Sherds,
            (_, name) if BLOCK_STATE_FIELDS.contains(&name) => Self::State,
            _ => Self::Other,
        }
    }
}

fn is_stack(compound: &NbtCompound) -> bool {
    matches!(
        compound.get(COUNT),
        Some(NbtTag::Byte(_) | NbtTag::Short(_) | NbtTag::Int(_) | NbtTag::Long(_))
    ) || matches!(compound.get(COMPONENTS), Some(NbtTag::Compound(_)))
}

impl NbtRules {
    pub fn saved_data(&self, hop: Direction, tag: &mut NbtTag) -> u64 {
        let lost = self.body(hop, tag);
        if hop == Direction::Down {
            self.short_keys(tag, Position::Entity, "");
        }
        lost
    }

    pub fn saved_compound(&self, compound: &mut NbtCompound) -> u64 {
        let lost = self.body_compound(compound);
        self.short_compound(compound, Position::Entity);
        lost
    }

    pub fn map_short_keys(&self, block_entity: &mut NbtCompound) {
        self.short_compound(block_entity, Position::Entity);
    }

    pub fn map_short_equipment_keys(&self, equipment: &mut NbtCompound) {
        self.short_compound(equipment, Position::ItemHolder);
    }

    fn short_keys(&self, tag: &mut NbtTag, position: Position, field: &str) {
        match tag {
            NbtTag::Compound(compound) => self.short_compound(compound, position),
            NbtTag::List(list) => {
                for element in list {
                    self.short_keys(element, position, field);
                }
            }
            NbtTag::String(key) if matches!(position, Position::State | Position::Sherds) => {
                self.short_key(field, key);
            }
            _ => {}
        }
    }

    fn short_compound(&self, compound: &mut NbtCompound, position: Position) {
        if position == Position::State {
            apply_short_block_rules(compound, self.blocks);
        }
        let id = matches!(
            position,
            Position::Entity | Position::Item | Position::State
        ) || is_stack(compound);
        for (name, child) in &mut compound.child_tags {
            if self.keeps_values_of(name) {
                continue;
            }
            match child {
                NbtTag::String(key)
                    if id && name == ID || position == Position::State && name == NAME =>
                {
                    self.short_key(name, key);
                }
                NbtTag::String(key) => {
                    if matches!(position.of_field(name), Position::State | Position::Sherds) {
                        self.short_key(name, key);
                    }
                }
                _ => self.short_keys(child, position.of_field(name), name),
            }
        }
    }

    fn short_key(&self, field: &str, key: &mut String) {
        if key.contains(':') && !key.starts_with(':') {
            return;
        }
        if let Some(substitute) = self.substitute(self.preference(field), key) {
            *key = substitute.to_string();
        }
    }
}

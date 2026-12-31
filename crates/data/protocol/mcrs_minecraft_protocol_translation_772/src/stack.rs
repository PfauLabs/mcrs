use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_item_shape::Fate;
use mcrs_minecraft_protocol_translation_rules::ComponentAt;
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::hop_patch;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{Budget, NetworkTag};
use mcrs_minecraft_protocol::wire::reserved_vec;
use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::{Editor, Malformed, TranslateError};
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::same_key;
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, item_packet, item_route, mapped_component, no_prelude,
};

use crate::body::NBT_RULES;
use crate::profile;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

const NBT_COMPOUND: u8 = 10;
const ID: &str = "id";
const ABSENT_SKIN: [u8; 4] = [0; 4];
const FULL: bool = true;
const PARTIAL: bool = false;
const OCCUPANT_NBT_DEPTH: u32 = 2;
const MIN_OCCUPANT_BYTES: usize = 3;

pub(crate) static RULES: StackRules = StackRules {
    nbt: &NBT_RULES,
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::Drop,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::Name,
    displayed: StackForm::Stack,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules::NATIVE,
};

pub(crate) fn item_packets(
    hop: &HopContext,
    session: &mut SessionState,
    rebuilt: &mut Vec<u8>,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let Some(route) = item_route(&hop.plans, id)? else {
        return Ok(false);
    };
    let mut stacks = Stacks::new(
        &hop.down,
        &session.registries.writer.get().holder_ids,
        &mut session.counters.degraded,
    );
    item_packet(&RULES, route, &mut stacks, rebuilt, body, out).map(|()| true)
}

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    RULES.down(stacks, editor)
}

fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}

fn patch<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
) -> Result<(), ShapeError> {
    hop_patch(core, input, level, Cases)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    EntityData,
    BlockEntityData,
    Bees,
    Profile,
}

fn special(core: &StackSplice<'_, '_, '_>, component: ComponentType) -> Option<Special> {
    match core.component_key(component)? {
        DataComponentType::EntityData => Some(Special::EntityData),
        DataComponentType::BlockEntityData => Some(Special::BlockEntityData),
        DataComponentType::Bees => Some(Special::Bees),
        DataComponentType::Profile => Some(Special::Profile),
        _ => None,
    }
}

fn compound(span: &[u8]) -> Option<NbtCompound> {
    if span.first() != Some(&NBT_COMPOUND) {
        return None;
    }
    NbtCompound::decode(&mut &*span).ok()
}

fn type_id(compound: &NbtCompound, keys: &[&str]) -> Option<i32> {
    let key = compound
        .child_tags
        .iter()
        .find_map(|(name, tag)| match tag {
            NbtTag::String(key) if name == ID => Some(key.as_str()),
            _ => None,
        })?;
    let index = keys.iter().position(|known| same_key(known, key))?;
    i32::try_from(index).ok()
}

struct Cases;

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
}

impl<'a> Splice<'_, '_, 'a, '_> {
    fn hop(&self) -> Direction {
        self.core.direction()
    }

    fn entity_names(&mut self) -> Result<&'static [&'static str], ShapeError> {
        let order = self
            .newer()
            .entity_types
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        Ok(order.names())
    }

    fn block_entity_names(&mut self) -> Result<&'static [&'static str], ShapeError> {
        let order = self
            .newer()
            .block_entity_types
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        Ok(order.names())
    }

    fn newer(&self) -> &'static Layouts {
        let remaps = self.core.remaps();
        match self.hop() {
            Direction::Down => remaps.from,
            Direction::Up => remaps.to,
        }
    }

    fn typed_down(
        &mut self,
        keys: &[&str],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let compound = self.keyed_compound(keys, input, level.saturating_sub(1))?;
        self.core.replace(at, input, &compound).map(drop)
    }

    fn keyed_compound(
        &mut self,
        keys: &[&str],
        input: &mut &'a [u8],
        nbt_level: u32,
    ) -> Result<NbtCompound, ShapeError> {
        let id = self.var_int(input)?;
        let key = usize::try_from(id)
            .ok()
            .and_then(|index| keys.get(index))
            .ok_or_else(|| self.core.fail(malformed()))?;
        let span = self.tag_below(input, nbt_level)?;
        let mut compound = compound(span).ok_or_else(|| self.core.fail(malformed()))?;
        compound.put_string(ID, key.to_string());
        Ok(compound)
    }

    fn tag_below(&mut self, input: &mut &'a [u8], level: u32) -> Result<&'a [u8], ShapeError> {
        NetworkTag::read_below(input, level, &mut Budget::unlimited())
            .map(NetworkTag::as_bytes)
            .map_err(|_| self.core.fail(malformed()))
    }

    fn var_int(&mut self, input: &mut &'a [u8]) -> Result<i32, ShapeError> {
        VarInt::decode(input)
            .map(|value| value.0)
            .map_err(|_| self.core.fail(malformed()))
    }

    fn occupants(&mut self, input: &mut &'a [u8]) -> Result<usize, ShapeError> {
        let count = self.var_int(input)?;
        usize::try_from(count).map_err(|_| self.core.fail(malformed()))
    }

    fn bees_down(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let keys = self.entity_names()?;
        let at = *input;
        let nbt_level = level.saturating_sub(OCCUPANT_NBT_DEPTH);
        let count = self.occupants(input)?;
        let mut occupants = reserved_vec(count.min(input.len() / MIN_OCCUPANT_BYTES));
        for _ in 0..count {
            let compound = self.keyed_compound(keys, input, nbt_level)?;
            let ticks_in_hive = VarInt(self.var_int(input)?);
            let min_ticks_in_hive = VarInt(self.var_int(input)?);
            occupants.push((compound, ticks_in_hive, min_ticks_in_hive));
        }
        self.core.replace(at, input, &occupants).map(drop)
    }

    fn bees_up(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let keys = self.entity_names()?;
        let at = *input;
        let nbt_level = level.saturating_sub(OCCUPANT_NBT_DEPTH);
        let count = self.occupants(input)?;
        let mut occupants = reserved_vec(count.min(input.len() / MIN_OCCUPANT_BYTES));
        let mut pruned = 0u64;
        for _ in 0..count {
            let span = self.tag_below(input, nbt_level)?;
            let ticks_in_hive = VarInt(self.var_int(input)?);
            let min_ticks_in_hive = VarInt(self.var_int(input)?);
            let typed = compound(span)
                .and_then(|compound| type_id(&compound, keys).map(|id| (id, compound)));
            let Some((id, mut compound)) = typed else {
                pruned = pruned.saturating_add(1);
                continue;
            };
            compound.child_tags.retain(|(name, _)| name != ID);
            let compound = older_forms(compound, &mut pruned);
            occupants.push((VarInt(id), compound, ticks_in_hive, min_ticks_in_hive));
        }
        self.core.count(pruned);
        self.core.replace(at, input, &occupants).map(drop)
    }

    fn typed_up(
        &mut self,
        keys: &[&str],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<Fate, ShapeError> {
        let at = *input;
        let span = self.tag_below(input, level.saturating_sub(1))?;
        let typed =
            compound(span).and_then(|compound| type_id(&compound, keys).map(|id| (id, compound)));
        let Some((id, mut compound)) = typed else {
            return Ok(Fate::Removed);
        };
        compound.child_tags.retain(|(name, _)| name != ID);
        let mut lost = 0;
        let compound = older_forms(compound, &mut lost);
        self.core.count(lost);
        self.core
            .replace(at, input, &(VarInt(id), &compound))
            .map(|_| Fate::Kept)
    }

    fn profile_id(&mut self) -> Result<u16, ShapeError> {
        self.core
            .remaps()
            .from
            .profile()
            .ok_or_else(|| self.core.fail(TranslateError::Internal))
    }

    fn profile_down(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        let profile = self.profile_id()?;
        self.core.remaps().from.stacks.check(
            ComponentType(profile),
            input,
            level,
            &mut Budget::unlimited(),
        )?;
        let mut fields = at;
        let read = profile::read_773(&mut fields).map_err(|error| self.core.fail(error))?;
        let skin = fields
            .len()
            .checked_sub(input.len())
            .and_then(|len| fields.get(..len))
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        if skin != ABSENT_SKIN {
            self.core.count(1);
        }
        self.core
            .replace(
                at,
                input,
                &(read.name, read.uuid, RawBytes(read.properties)),
            )
            .map(drop)
    }

    fn profile_up(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        let profile = self.profile_id()?;
        self.core.remaps().from.stacks.check(
            ComponentType(profile),
            input,
            level,
            &mut Budget::unlimited(),
        )?;
        let mut fields = at;
        let read = profile::read_772(&mut fields).map_err(|error| self.core.fail(error))?;
        let properties = RawBytes(read.properties);
        match (read.name, read.uuid) {
            (Some(name), Some(uuid)) => {
                self.core
                    .replace(at, input, &((FULL, uuid, name), properties, ABSENT_SKIN))
            }
            (name, uuid) => {
                self.core
                    .replace(at, input, &((PARTIAL, name, uuid), properties, ABSENT_SKIN))
            }
        }
        .map(drop)
    }
}

fn older_forms(compound: NbtCompound, lost: &mut u64) -> NbtCompound {
    let mut tag = NbtTag::Compound(compound);
    *lost = lost.saturating_add(NBT_RULES.tree(Direction::Up, &mut tag));
    match tag {
        NbtTag::Compound(compound) => compound,
        _ => NbtCompound::new(),
    }
}

impl<'a> ComponentRule<'a> for Cases {
    fn component(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Option<Fate>, ShapeError> {
        let ComponentAt {
            component,
            input,
            level,
            ..
        } = at;
        let mut splice = Splice { core };
        let fate = match (special(splice.core, component), splice.hop()) {
            (Some(Special::EntityData), Direction::Down) => {
                let keys = splice.entity_names()?;
                splice.typed_down(keys, input, level)?;
                Fate::Kept
            }
            (Some(Special::EntityData), Direction::Up) => {
                let keys = splice.entity_names()?;
                splice.typed_up(keys, input, level)?
            }
            (Some(Special::BlockEntityData), Direction::Down) => {
                let keys = splice.block_entity_names()?;
                splice.typed_down(keys, input, level)?;
                Fate::Kept
            }
            (Some(Special::BlockEntityData), Direction::Up) => {
                let keys = splice.block_entity_names()?;
                splice.typed_up(keys, input, level)?
            }
            (Some(Special::Bees), Direction::Down) => {
                splice.bees_down(input, level)?;
                Fate::Kept
            }
            (Some(Special::Bees), Direction::Up) => {
                splice.bees_up(input, level)?;
                Fate::Kept
            }
            (Some(Special::Profile), Direction::Down) => {
                splice.profile_down(input, level)?;
                Fate::Kept
            }
            (Some(Special::Profile), Direction::Up) => {
                splice.profile_up(input, level)?;
                Fate::Kept
            }
            (None, _) => return Ok(None),
        };
        Ok(Some(fate))
    }
}

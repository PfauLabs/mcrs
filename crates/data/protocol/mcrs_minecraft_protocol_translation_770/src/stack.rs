use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{
    Cut, IdForm, NameTable, NodeId, Patch, PatchEntry, Shape, ShapeError, Token, WireCheck,
    WireSink,
};
use mcrs_minecraft_item_shape_codec::SavedPlace;
use mcrs_minecraft_nbt::split_wire;
use mcrs_minecraft_protocol::nbt::split_wire_below;
use mcrs_minecraft_protocol::{Decode, Encode, RawBytes, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    Direction, Editor, Malformed, RepeatedIds, TranslateError, sound_holder,
};
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Count, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, mapped_component, no_prelude, same_key, slot_display,
    substitute_key,
};

use crate::body::{self, HOVERS};
use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES, SOUND_IDS};

const ITEM: &str = "minecraft:item";
const SHEARING_SOUND: &str = "minecraft:item.shears.snip";
const HIDDEN_DEFAULT: i32 = 0;
const OVERRIDE: i32 = 2;

pub(crate) static RULES: StackRules = StackRules {
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::Fail,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::Name,
    displayed: StackForm::Stack,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules {
        repeated: RepeatedIds::Drop,
        ..RecipeRules::NATIVE
    },
    text: |e, field| HOVERS.text(e, field),
};

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    RULES.down(stacks, editor)
}

fn patch<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
) -> Result<(), ShapeError> {
    let shapes = &core.remaps().from.stacks;
    shapes.patch(input, level, &mut Splice { core })
}

#[derive(Clone, Copy)]
enum Special {
    AttributeModifiers,
    Equippable,
    UseCooldown,
    Holder,
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
}

fn encoded(shape: &mut Vec<u8>, value: &impl Encode) -> Result<(), TranslateError> {
    value.encode(shape).map_err(|_| TranslateError::Internal)
}

impl<'a> Splice<'_, '_, 'a, '_> {
    fn special(&self, component: ComponentType) -> Option<Special> {
        match self.core.component_key(component)? {
            DataComponentType::AttributeModifiers => Some(Special::AttributeModifiers),
            DataComponentType::Equippable => Some(Special::Equippable),
            DataComponentType::UseCooldown if self.core.direction() == Direction::Down => {
                Some(Special::UseCooldown)
            }
            DataComponentType::UseRemainder
            | DataComponentType::ChargedProjectiles
            | DataComponentType::BundleContents
            | DataComponentType::Container
                if self.core.direction() == Direction::Down =>
            {
                Some(Special::Holder)
            }
            _ => None,
        }
    }

    fn read<T: Decode<'a>>(&mut self, input: &mut &'a [u8]) -> Result<T, ShapeError> {
        T::decode(input).map_err(|_| self.core.fail(TranslateError::Malformed(Malformed::Stack)))
    }

    fn var_int(&mut self, input: &mut &'a [u8]) -> Result<i32, ShapeError> {
        self.read::<VarInt>(input).map(|value| value.0)
    }

    fn id(&mut self, input: &mut &'a [u8]) -> Result<u32, ShapeError> {
        let id = self.var_int(input)?;
        u32::try_from(id).map_err(|_| self.core.fail(TranslateError::Malformed(Malformed::Stack)))
    }

    fn write(&mut self, out: &mut Vec<u8>, value: &impl Encode) -> Result<(), ShapeError> {
        encoded(out, value).map_err(|error| self.core.fail(error))
    }

    fn mapped(&mut self, id: Result<u32, TranslateError>) -> Result<VarInt, ShapeError> {
        let id = id.map_err(|error| self.core.fail(error))?;
        self.core.var_int(id)
    }

    fn attribute_modifiers(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        let down = self.core.direction() == Direction::Down;
        let Some(attributes) = self.core.remaps().attribute.as_ref() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let mut out = Vec::new();
        let mut kept = 0i32;
        for _ in 0..self.id(input)? {
            let source = self.id(input)?;
            let start = *input;
            let _: &str = self.read(input)?;
            let _: f64 = self.read(input)?;
            self.var_int(input)?;
            self.var_int(input)?;
            let fields = start
                .len()
                .checked_sub(input.len())
                .and_then(|len| start.get(..len))
                .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
            let mut display = HIDDEN_DEFAULT;
            if down {
                display = self.var_int(input)?;
                if display == OVERRIDE {
                    split_wire_below(input, level.saturating_sub(1))
                        .map_err(|_| self.core.fail(TranslateError::Malformed(Malformed::Stack)))?;
                }
                if attributes.get(source).is_none() {
                    self.core.count(1);
                    continue;
                }
            }
            let target = self.mapped(attributes.map(source))?;
            self.write(&mut out, &target)?;
            self.write(&mut out, &RawBytes(fields))?;
            if !down {
                self.write(&mut out, &VarInt(HIDDEN_DEFAULT))?;
            } else if display != HIDDEN_DEFAULT {
                self.core.count(1);
            }
            kept = kept.saturating_add(1);
        }
        self.core
            .replace(at, input, &(VarInt(kept), RawBytes(&out)))
            .map(drop)
    }

    fn sound(&mut self, input: &mut &'a [u8], out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let holder = self.id(input)?;
        let Some(id) = holder.checked_sub(1) else {
            let mut key: String = self.read(input)?;
            let range: Option<f32> = self.read(input)?;
            match self.core.direction() {
                Direction::Down => substitute_key(&KEY_SUBSTITUTES, &mut key),
                Direction::Up => substitute_key(&KEY_RENAMES, &mut key),
            }
            return self.write(out, &(VarInt(0), key, range));
        };
        let mapped = sound_holder(&self.core.remaps().sound_event, id)
            .map_err(|error| self.core.fail(error))?;
        self.write(out, &mapped)
    }

    fn shearing_sound(&mut self, out: &mut Vec<u8>) -> Result<(), ShapeError> {
        let holder = SOUND_IDS
            .iter()
            .find(|sound| sound.key == SHEARING_SOUND)
            .and_then(|sound| sound.newer)
            .and_then(|id| id.checked_add(1))
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        let holder = self.core.var_int(holder)?;
        self.write(out, &holder)
    }

    fn entity_type(&mut self, id: u32) -> Result<Option<VarInt>, ShapeError> {
        let remaps = self.core.remaps();
        if self.core.direction() == Direction::Down {
            let (Some(newer), Some(older)) = (remaps.from.entity_types, remaps.to.entity_types)
            else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let gone = usize::try_from(id)
                .ok()
                .and_then(|id| newer.names().get(id))
                .is_some_and(|key| !older.names().iter().any(|known| same_key(known, key)));
            if gone {
                return Ok(None);
            }
        }
        self.mapped(remaps.entity_type.map(id)).map(Some)
    }

    fn allowed_entities(
        &mut self,
        input: &mut &'a [u8],
        out: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let present: bool = self.read(input)?;
        self.write(out, &present)?;
        if !present {
            return Ok(());
        }
        let Some(count) = self.id(input)?.checked_sub(1) else {
            let tag: &str = self.read(input)?;
            self.write(out, &VarInt(0))?;
            return self.write(out, &tag);
        };
        let mut ids = Vec::new();
        let mut kept = 1u32;
        for _ in 0..count {
            let id = self.id(input)?;
            if let Some(target) = self.entity_type(id)? {
                self.write(&mut ids, &target)?;
                kept = kept.saturating_add(1);
            }
        }
        let kept = self.core.var_int(kept)?;
        self.write(out, &kept)?;
        self.write(out, &RawBytes(&ids))
    }

    fn equippable(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        let down = self.core.direction() == Direction::Down;
        let mut out = Vec::new();
        let slot = self.var_int(input)?;
        self.write(&mut out, &VarInt(slot))?;
        self.sound(input, &mut out)?;
        for _ in 0..2 {
            let asset: Option<&str> = self.read(input)?;
            self.write(&mut out, &asset)?;
        }
        self.allowed_entities(input, &mut out)?;
        for _ in 0..4 {
            let flag: bool = self.read(input)?;
            self.write(&mut out, &flag)?;
        }
        if down {
            let _: bool = self.read(input)?;
            if self.id(input)? == 0 {
                let _: (&str, Option<f32>) = self.read(input)?;
            }
        } else {
            self.write(&mut out, &false)?;
            self.shearing_sound(&mut out)?;
        }
        self.core.replace(at, input, &RawBytes(&out)).map(drop)
    }

    fn use_cooldown(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        let seconds: f32 = self.read(input)?;
        let Some(mut group) = self.read::<Option<String>>(input)? else {
            return Ok(());
        };
        let Some(row) = KEY_SUBSTITUTES
            .iter()
            .find(|row| row.registry == ITEM && same_key(row.key, &group))
        else {
            return Ok(());
        };
        group.clear();
        group.push_str(row.substitute);
        self.core
            .replace(at, input, &(seconds, Some(group)))
            .map(drop)
    }

    fn source_only_attribute_named(&mut self, mut nbt: &'a [u8]) -> Result<bool, ShapeError> {
        let start = nbt;
        split_wire(&mut nbt)
            .map_err(|_| self.core.fail(TranslateError::Malformed(Malformed::Stack)))?;
        let tag = self.core.saved_tag(Token {
            at: start,
            rest: nbt,
        })?;
        Ok(body::names_source_only_attribute(&tag))
    }

    fn custom_data_predicate(&self, node: NodeId) -> bool {
        let from = self.core.remaps().from;
        from.data_component_predicate_types
            .and_then(|order| {
                order.names().iter().position(|key| {
                    same_key(key, DataComponentPredicateType::CustomData.as_static_str())
                })
            })
            .and_then(|at| u16::try_from(at).ok())
            .is_some_and(|at| from.stacks.predicate_root(at) == Some(node))
    }

    fn saved_down(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        if self.core.direction() == Direction::Up {
            return Ok(());
        }
        let remaps = self.core.remaps();
        let shapes = remaps.from.stacks;
        let debug_stick = remaps
            .from
            .component_id(DataComponentType::DebugStickState)
            .and_then(|component| shapes.component_root(ComponentType(component)))
            .is_some_and(
                |root| matches!(shapes.node(root), Some(Shape::SavedNbt(inner)) if *inner == node),
            );
        let walk: fn(&mut _) -> u64 = if debug_stick {
            body::debug_stick
        } else if SavedPlace::of(shapes, remaps.to.stacks, node).is_some()
            && !self.custom_data_predicate(node)
        {
            body::saved
        } else {
            return Ok(());
        };
        let mut tag = self.core.saved_tag(nbt)?;
        let before = tag.clone();
        let lost = walk(&mut tag);
        self.core.count(lost);
        if tag != before {
            self.core.replace(nbt.at, nbt.rest, &tag)?;
        }
        Ok(())
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        if self.core.direction() == Direction::Down
            && table == NameTable::DataComponentPredicateType
            && self.core.predicate_key(id) == Some(DataComponentPredicateType::AttributeModifiers)
            && self.source_only_attribute_named(token.rest)?
        {
            self.core.discard_predicate(token)?;
            return Ok(id);
        }
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.core.retarget_component(raw, token)
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some()
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match self.special(component) {
            Some(Special::AttributeModifiers) => self.attribute_modifiers(input, level),
            Some(Special::Equippable) => self.equippable(input),
            Some(Special::UseCooldown) => self.use_cooldown(input),
            Some(Special::Holder) => self.core.holder(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        self.saved_down(node, nbt)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        self.core.recount(count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        self.core.cut(from, to, kind)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.core.text(token)
    }
}

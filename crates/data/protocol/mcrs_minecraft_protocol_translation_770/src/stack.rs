use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_protocol_translation_rules::ComponentAt;
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::Taken;
use mcrs_minecraft_protocol_translation_rules::hop_patch;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::{NodeId, ShapeError, Token};
use mcrs_minecraft_protocol::nbt::split_wire_below;
use mcrs_minecraft_protocol::{Decode, Encode, RawBytes, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    Direction, Editor, Malformed, RepeatedIds, TranslateError, sound_holder,
};
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, KeySubstitute, MissingComponent, RecipeRules, RemovalCut, StackForm,
    StackRules, StackSplice, Stacks, TagForm, mapped_component, no_prelude, slot_display,
};

use crate::body::NBT_RULES;
use crate::data::{KEY_RENAMES, KEY_SUBSTITUTES, SOUND_IDS};

const ENTITY_TYPE: &str = "minecraft:entity_type";
const SHEARING_SOUND: &str = "minecraft:item.shears.snip";
const HIDDEN_DEFAULT: i32 = 0;
const OVERRIDE: i32 = 2;

pub(crate) static RULES: StackRules = StackRules {
    nbt: &NBT_RULES,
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
    hop_patch(core, input, level, Cases)
}

#[derive(Clone, Copy)]
enum Special {
    AttributeModifiers,
    Equippable,
    Holder,
}

struct Cases;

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
            let table: &[KeySubstitute] = match self.core.direction() {
                Direction::Down => &KEY_SUBSTITUTES,
                Direction::Up => &KEY_RENAMES,
            };
            if let Some(row) = KeySubstitute::rows(table, &key).first() {
                key = row.substitute.into();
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
            .and_then(|sound| sound.newer.checked_add(1))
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
            let gone = newer.key(id).is_some_and(|key| {
                older.id(key).is_none()
                    && KeySubstitute::of(&KEY_SUBSTITUTES, key.as_static_str(), ENTITY_TYPE)
                        .is_none()
            });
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
            } else {
                self.core.count(1);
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
}

impl<'a> ComponentRule<'a> for Cases {
    fn component(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Taken, ShapeError> {
        let ComponentAt {
            walk,
            component,
            root,
            input,
            level,
        } = at;
        let mut splice = Splice { core };
        match splice.special(component) {
            Some(Special::AttributeModifiers) => splice.attribute_modifiers(input, level)?,
            Some(Special::Equippable) => splice.equippable(input)?,
            Some(Special::Holder) => splice.core.holder(walk, root, input, level)?,
            None => return Ok(Taken::No),
        }
        Ok(Taken::Yes)
    }

    fn saved(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        node: NodeId,
        nbt: Token<'a>,
    ) -> Result<SavedNbt, ShapeError> {
        if core.direction() == Direction::Up {
            return Ok(SavedNbt::Kept);
        }
        core.saved_nbt(node, nbt)
    }
}

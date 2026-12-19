use alloc::vec::Vec;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_nbt::MAX_DEPTH;

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::Hovers;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::data::registry_ids::v776 as older;
use crate::data::registry_ids::v777 as newer;

pub(crate) const STACK_COMPONENTS_LEVEL: u32 = 2;
pub(crate) const POTION_COMPOUND_TAG: u8 = 10;
pub(crate) const NBT_END: u8 = 0;
pub(crate) const NBT_COMPOUND: u8 = 10;
pub(crate) const NBT_STRING: u8 = 8;
pub(crate) const NBT_LIST: u8 = 9;
pub(crate) const POTIONS: &[u8] = b"potions";
const EFFECTS: &[u8] = b"effects";
pub(crate) const MIN_USE_SECONDS: f32 = 0.05;
pub(crate) const DARKER_TRIM_ASSETS: [&str; 5] = ["iron", "netherite", "copper", "gold", "diamond"];

pub struct Stacks<'s> {
    pub(crate) remaps: &'s Remaps,
    pub(crate) holders: &'s [HolderId],
    pub(crate) dropped: &'s mut u64,
}

impl<'s> Stacks<'s> {
    #[must_use]
    pub fn new(remaps: &'s Remaps, holders: &'s [HolderId], dropped: &'s mut u64) -> Self {
        Self {
            remaps,
            holders,
            dropped,
        }
    }

    #[must_use]
    pub fn remaps(&self) -> &'s Remaps {
        self.remaps
    }

    #[must_use]
    pub fn holders(&self) -> &'s [HolderId] {
        self.holders
    }

    pub fn count_drop(&mut self) {
        self.count_drops(1);
    }

    pub fn count_drops(&mut self, count: u64) {
        *self.dropped = self.dropped.saturating_add(count);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TagForm {
    Name,
    HolderSet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AdvancementPosition {
    InDisplay,
    AfterRequirements,
}

pub type StackWalk = fn(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

pub type RequiredWalk =
    fn(&mut Stacks<'_>, &mut Editor<'_, '_>, &mut Vec<u8>) -> Result<(), TranslateError>;

pub struct StackRules {
    pub stack: StackWalk,
    pub template: StackWalk,
    pub required: RequiredWalk,
    pub component: fn(&Remaps, u32) -> Option<u32>,
    pub tags: TagForm,
    pub advancement: AdvancementPosition,
    pub hovers: &'static Hovers,
}

pub(crate) fn component_down(remaps: &Remaps, source: u32) -> Option<u32> {
    if source == u32::from(newer::data_component_type::ATTACK_ANIMATION) {
        Some(u32::from(older::data_component_type::SWING_ANIMATION))
    } else {
        remaps.data_component_type.get(source)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StackForm {
    Stack,
    Template,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hop {
    Down,
    Up,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Special {
    PotDecorations,
    Trim,
    Instrument,
    ConsumeEffects,
    MapDecorations,
    NbtData,
    Holder,
}

pub(crate) const HOLDERS: [u16; 5] = [
    newer::data_component_type::BUNDLE_CONTENTS,
    newer::data_component_type::CONTAINER,
    newer::data_component_type::CHARGED_PROJECTILES,
    newer::data_component_type::USE_REMAINDER,
    newer::data_component_type::SULFUR_CUBE_CONTENT,
];

pub(crate) fn special(hop: Hop, component: ComponentType) -> Option<Special> {
    let (pots, trim, instrument, nbt) = match hop {
        Hop::Down => (
            newer::data_component_type::POT_DECORATIONS,
            newer::data_component_type::TRIM,
            newer::data_component_type::INSTRUMENT,
            [
                newer::data_component_type::ENTITY_DATA,
                newer::data_component_type::BUCKET_ENTITY_DATA,
                newer::data_component_type::BLOCK_ENTITY_DATA,
            ],
        ),
        Hop::Up => (
            older::data_component_type::POT_DECORATIONS,
            older::data_component_type::TRIM,
            older::data_component_type::INSTRUMENT,
            [
                older::data_component_type::ENTITY_DATA,
                older::data_component_type::BUCKET_ENTITY_DATA,
                older::data_component_type::BLOCK_ENTITY_DATA,
            ],
        ),
    };
    let id = component.0;
    if hop == Hop::Down && id == newer::data_component_type::MAP_DECORATIONS {
        Some(Special::MapDecorations)
    } else if hop == Hop::Down && HOLDERS.contains(&id) {
        Some(Special::Holder)
    } else if nbt.contains(&id) {
        Some(Special::NbtData)
    } else if id == pots {
        Some(Special::PotDecorations)
    } else if id == trim {
        Some(Special::Trim)
    } else if id == instrument {
        Some(Special::Instrument)
    } else if id == older::data_component_type::CONSUMABLE
        || id == older::data_component_type::DEATH_PROTECTION
    {
        Some(Special::ConsumeEffects)
    } else {
        None
    }
}

pub(crate) fn effect_cases<'t>(walk: WireCheck<'t>, field: &Field) -> Option<&'t [NodeId]> {
    let Some(Shape::List { item, .. }) = walk.node(field.shape) else {
        return None;
    };
    match walk.node(*item) {
        Some(Shape::Choice {
            tag:
                Tag::Entry {
                    registry: NameTable::ConsumeEffectType,
                    ..
                },
            cases,
            ..
        }) => Some(cases),
        _ => None,
    }
}

pub(crate) fn is_teleport(fields: &[Field]) -> bool {
    fields.iter().any(|field| field.name == "diameter")
}

pub(crate) fn plain_side(mut side: &[u8]) -> Result<bool, TranslateError> {
    stack_var_int(&mut side)?;
    let count = stack_var_int(&mut side)?;
    let added = stack_var_int(&mut side)?;
    let removed = stack_var_int(&mut side)?;
    Ok(count == 1 && added == 0 && removed == 0)
}

pub(crate) struct PotionPredicate<'s> {
    pub(crate) potions: Option<(u8, &'s [u8])>,
    pub(crate) effects: bool,
}

pub(crate) fn potions(span: &[u8]) -> Result<PotionPredicate<'_>, ()> {
    let mut rest = match span.split_first() {
        Some((&POTION_COMPOUND_TAG, rest)) => rest,
        _ => return Err(()),
    };
    let mut predicate = PotionPredicate {
        potions: None,
        effects: false,
    };
    loop {
        let (&tag, tail) = rest.split_first().ok_or(())?;
        if tag == NBT_END {
            return Ok(predicate);
        }
        let (length, tail) = tail.split_first_chunk::<2>().ok_or(())?;
        let (name, tail) = tail
            .split_at_checked(usize::from(u16::from_be_bytes(*length)))
            .ok_or(())?;
        let mut after = tail;
        skip_payload(tag, &mut after, MAX_DEPTH)?;
        if name == POTIONS {
            if tag != NBT_STRING && tag != NBT_LIST {
                return Err(());
            }
            let used = tail.len().checked_sub(after.len()).ok_or(())?;
            predicate.potions = Some((tag, tail.get(..used).ok_or(())?));
        } else if name == EFFECTS {
            predicate.effects = true;
        }
        rest = after;
    }
}

fn skip_payload(tag: u8, input: &mut &[u8], depth: u32) -> Result<(), ()> {
    let fixed = |input: &mut &[u8], count: usize| {
        *input = input.get(count..).ok_or(())?;
        Ok(())
    };
    let int = |input: &mut &[u8]| {
        let (bytes, rest) = input.split_first_chunk::<4>().ok_or(())?;
        *input = rest;
        usize::try_from(i32::from_be_bytes(*bytes)).map_err(|_| ())
    };
    let short = |input: &mut &[u8]| {
        let (bytes, rest) = input.split_first_chunk::<2>().ok_or(())?;
        *input = rest;
        Ok(usize::from(u16::from_be_bytes(*bytes)))
    };
    match tag {
        1 => fixed(input, 1),
        2 => fixed(input, 2),
        3 | 5 => fixed(input, 4),
        4 | 6 => fixed(input, 8),
        7 => {
            let count = int(input)?;
            fixed(input, count)
        }
        NBT_STRING => {
            let count = short(input)?;
            fixed(input, count)
        }
        NBT_LIST => {
            let depth = depth.checked_sub(1).ok_or(())?;
            let (&element, rest) = input.split_first().ok_or(())?;
            *input = rest;
            for _ in 0..int(input)? {
                skip_payload(element, input, depth)?;
            }
            Ok(())
        }
        POTION_COMPOUND_TAG => {
            let depth = depth.checked_sub(1).ok_or(())?;
            loop {
                let (&entry, rest) = input.split_first().ok_or(())?;
                *input = rest;
                if entry == NBT_END {
                    return Ok(());
                }
                let name = short(input)?;
                fixed(input, name)?;
                skip_payload(entry, input, depth)?;
            }
        }
        11 => {
            let count = int(input)?;
            fixed(input, count.checked_mul(4).ok_or(())?)
        }
        12 => {
            let count = int(input)?;
            fixed(input, count.checked_mul(8).ok_or(())?)
        }
        _ => Err(()),
    }
}

pub(crate) fn holder_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    let count = VarInt::decode(input).map_err(|_| ShapeError::Malformed)?;
    u32::try_from(count.0).map_err(|_| ShapeError::Malformed)
}

pub(crate) fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| malformed())
}

pub(crate) const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}

use crate::block_entity;
use crate::body;
use crate::renames;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DataComponentType, MAP_COLOR_776,
};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_nbt::COMPOUND_ID;
use mcrs_minecraft_nbt::END_ID;
use mcrs_minecraft_nbt::LIST_ID;
use mcrs_minecraft_nbt::STRING_ID;
use mcrs_minecraft_nbt::WireEntries;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::AdvancementPosition;
use mcrs_minecraft_protocol_translation_rules::Count;
use mcrs_minecraft_protocol_translation_rules::MissingComponent;
use mcrs_minecraft_protocol_translation_rules::RecipeRules;
use mcrs_minecraft_protocol_translation_rules::RemovalCut;
use mcrs_minecraft_protocol_translation_rules::StackForm;
use mcrs_minecraft_protocol_translation_rules::StackRules;
use mcrs_minecraft_protocol_translation_rules::StackSplice;
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::TagForm;
use mcrs_minecraft_protocol_translation_rules::no_prelude;
use mcrs_minecraft_protocol_translation_rules::slot_display;

pub(crate) const POTIONS: &[u8] = b"potions";
const NEWER_FORM_KEYS: [&[u8]; 2] = [b"potion_contents", b"pot_decorations"];
const EFFECTS: &[u8] = b"effects";
pub(crate) const MIN_USE_SECONDS: f32 = 0.05;

fn component(remaps: &Remaps, source: u32) -> Option<u32> {
    let mapped = || remaps.data_component_type.get(source);
    match remaps.direction() {
        Direction::Down => remaps
            .from
            .data_component_types
            .and_then(|order| order.key(source))
            .and_then(|key| renames::older_component(remaps.to, key))
            .or_else(mapped),
        Direction::Up => renames::newer_component(remaps.from, source)
            .and_then(|key| {
                remaps
                    .to
                    .data_component_types
                    .and_then(|order| order.id(key))
            })
            .or_else(mapped),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Special {
    PotDecorations,
    Trim,
    TrimMaterial,
    Instrument,
    ConsumeEffects,
    MapDecorations,
    NbtData,
    Bees,
    Holder,
}

pub(crate) fn special(hop: Direction, key: DataComponentType) -> Option<Special> {
    let down = hop == Direction::Down;
    match key {
        DataComponentType::MapDecorations if down => Some(Special::MapDecorations),
        DataComponentType::BundleContents
        | DataComponentType::Container
        | DataComponentType::ChargedProjectiles
        | DataComponentType::UseRemainder
        | DataComponentType::SulfurCubeContent
            if down =>
        {
            Some(Special::Holder)
        }
        DataComponentType::EntityData | DataComponentType::BlockEntityData => {
            Some(Special::NbtData)
        }
        DataComponentType::BucketEntityData if !down => Some(Special::NbtData),
        DataComponentType::Bees => Some(Special::Bees),
        DataComponentType::PotDecorations => Some(Special::PotDecorations),
        DataComponentType::Trim => Some(Special::Trim),
        DataComponentType::ProvidesTrimMaterial => Some(Special::TrimMaterial),
        DataComponentType::Instrument => Some(Special::Instrument),
        DataComponentType::Consumable | DataComponentType::DeathProtection => {
            Some(Special::ConsumeEffects)
        }
        _ => None,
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
    let Some((&COMPOUND_ID, entries)) = span.split_first() else {
        return Err(());
    };
    let mut predicate = PotionPredicate {
        potions: None,
        effects: false,
    };
    for entry in WireEntries::new(entries) {
        let entry = entry.map_err(|_| ())?;
        if entry.name == POTIONS {
            if entry.tag_id != STRING_ID && entry.tag_id != LIST_ID {
                return Err(());
            }
            predicate.potions = Some((entry.tag_id, entry.payload));
        } else if entry.name == EFFECTS {
            predicate.effects = true;
        }
    }
    Ok(predicate)
}

pub(crate) fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| malformed())
}

pub(crate) const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}

const POT_SIDES: usize = body::SHERD_SIDES.len();
const TRIM_PALETTE_PREFIX: &str = "minecraft:trim/";

pub(crate) static RULES: StackRules = StackRules {
    patch,
    prelude: no_prelude,
    slot_display,
    component,
    missing: MissingComponent::Drop,
    droppable: &[MAP_COLOR_776],
    removal_cut: RemovalCut::ByHistory,
    tags: TagForm::HolderSet,
    displayed: StackForm::Template,
    advancement: AdvancementPosition::AfterRequirements,
    recipes: RecipeRules::NATIVE,
    text: |e, field| body::HOVERS.text(e, field),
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
    shapes.patch(input, level, &mut Splice::new(core))
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Direction,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        let hop = core.direction();
        Self { core, hop }
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        let key = self.core.component_key(component)?;
        special(self.hop, key)
    }

    fn insert_text(&mut self, after: &Part<'a, ()>, parts: &[&str]) -> Result<(), ShapeError> {
        let length = parts.iter().map(|part| part.len()).sum::<usize>();
        let length = u32::try_from(length).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let length = self.core.var_int(length)?;
        self.core.insert(after, &length)?;
        for part in parts {
            self.core.insert(after, &RawBytes(part.as_bytes()))?;
        }
        Ok(())
    }

    fn read_text(&mut self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = VarInt::decode(input)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        let length = usize::try_from(length).map_err(|_| self.core.fail(malformed()))?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or_else(|| self.core.fail(malformed()))?;
        *input = rest;
        core::str::from_utf8(text).map_err(|_| self.core.fail(malformed()))
    }

    fn read_count(&mut self, input: &mut &'a [u8]) -> Result<u32, ShapeError> {
        let count = VarInt::decode(input)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        u32::try_from(count).map_err(|_| self.core.fail(malformed()))
    }

    fn pots(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let start = *input;
        let at = self.core.field(start, start)?;
        let sides =
            u32::try_from(fields.len()).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let sides = self.core.var_int(sides)?;
        self.core.insert(&at, &sides)?;
        let inner = level.saturating_add(1);
        for field in *fields {
            let Some(Shape::Optional(stack)) = walk.node(field.shape) else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
            *input = rest;
            if *present == 0 {
                let id = self.brick(self.core.remaps().to)?;
                let brick = self.core.var_int(id)?;
                self.core.insert(&at, &brick)?;
                continue;
            }
            let mut peek = *input;
            let item = VarInt::decode(&mut peek)
                .map_err(|_| self.core.fail(MALFORMED))?
                .0;
            let remap = self.core.remaps().item;
            let target = u32::try_from(item)
                .map_err(|_| self.core.fail(malformed()))
                .and_then(|item| remap.map(item).map_err(|error| self.core.fail(error)))?;
            let target = self.core.var_int(target)?;
            self.core.insert(&at, &target)?;
            if !plain_side(input).map_err(|error| self.core.fail(error))? {
                self.core.count(1);
            }
            walk.value(*stack, input, inner, &mut CheckOnly)?;
        }
        self.core.remove(start, input)
    }

    fn brick(&mut self, layouts: &Layouts) -> Result<u32, ShapeError> {
        layouts
            .items
            .and_then(|order| order.id(Item::Brick))
            .ok_or_else(|| self.core.fail(TranslateError::Internal))
    }

    fn pots_up(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let start = *input;
        let at = self.core.field(start, start)?;
        let listed = usize::try_from(self.read_count(input)?)
            .map_err(|_| self.core.fail(TranslateError::Internal))?;
        if listed > POT_SIDES {
            return Err(self.core.fail(malformed()));
        }
        let items = self.core.remaps().item;
        for side in 0..POT_SIDES {
            let id = if side < listed {
                self.read_count(input)?
            } else {
                self.brick(self.core.remaps().from)?
            };
            let target = items.map(id).map_err(|error| self.core.fail(error))?;
            let target = self.core.var_int(target)?;
            self.core
                .insert(&at, &(1u8, target, VarInt(1), (VarInt(0), VarInt(0))))?;
        }
        self.core.remove(start, input)
    }

    fn bees(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::List { item, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*item) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some((data, rest)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let inner = level.saturating_add(1);
        for _ in 0..self.read_count(input)? {
            match self.hop {
                Direction::Up => {
                    self.core
                        .rewrite_nbt(walk, data.shape, input, inner, |compound| {
                            block_entity::up(compound);
                            0
                        })?;
                }
                Direction::Down => {
                    self.core
                        .rewrite_nbt(walk, data.shape, input, inner, block_entity::down)?;
                }
            }
            walk.fields(rest, input, inner, self)?;
        }
        Ok(())
    }

    fn trim(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some((material, rest)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let at = *input;
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            walk.fields(core::slice::from_ref(material), input, level, self)?;
        } else {
            *input = peek;
            self.direct_material(walk, material.shape, at, input, level)?;
        }
        walk.fields(rest, input, level, self)
    }

    fn provided_material(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            return walk.value(root, input, level, self);
        }
        *input = peek;
        self.direct_material(walk, root, at, input, level)
    }

    fn direct_material(
        &mut self,
        walk: WireCheck<'_>,
        shape: NodeId,
        at: &'a [u8],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::EntryOrInline {
            inline: Some(inline),
            ..
        }) = walk.node(shape)
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*inline) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(description) = fields.last() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        self.trim_material(at, input)?;
        walk.fields(core::slice::from_ref(description), input, level, self)
    }

    fn trim_material(&mut self, at: &'a [u8], input: &mut &'a [u8]) -> Result<(), ShapeError> {
        if self.hop == Direction::Up {
            return self.trim_material_up(at, input);
        }
        let palette = self.read_text(input)?;
        let path = palette.split_once(':').map_or(palette, |(_, path)| path);
        let asset = path.rsplit_once('/').map_or(path, |(_, name)| name);
        let material = self.core.replace(at, input, &VarInt(0))?;
        self.insert_text(&material, &[asset])?;
        if body::DARKER_TRIM_ASSETS.contains(&asset) {
            self.core.insert(&material, &VarInt(1))?;
            self.insert_text(&material, &["minecraft:", asset])?;
            self.insert_text(&material, &[asset, "_darker"])
        } else {
            self.core.insert(&material, &VarInt(0))
        }
    }

    fn trim_material_up(&mut self, at: &'a [u8], input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let asset = self.read_text(input)?;
        for _ in 0..self.read_count(input)? {
            self.read_text(input)?;
            self.read_text(input)?;
        }
        let length = TRIM_PALETTE_PREFIX.len().saturating_add(asset.len());
        let length = u32::try_from(length).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let length = self.core.var_int(length)?;
        let palette = (
            VarInt(0),
            length,
            RawBytes(TRIM_PALETTE_PREFIX.as_bytes()),
            RawBytes(asset.as_bytes()),
        );
        self.core.replace(at, input, &palette).map(drop)
    }

    fn instrument(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::EntryOrInline {
            inline: Some(inline),
            ..
        }) = walk.node(root)
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*inline) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            return walk.value(root, input, level, self);
        }
        *input = peek;
        match (self.hop, fields) {
            (Direction::Down, [sound, _, range, damage, description]) => {
                walk.fields(core::slice::from_ref(sound), input, level, self)?;
                self.floor_use_duration(input)?;
                walk.fields(core::slice::from_ref(range), input, level, self)?;
                let at = *input;
                walk.fields(core::slice::from_ref(damage), input, level, &mut CheckOnly)?;
                let mut removed = at;
                if VarInt::decode(&mut removed)
                    .map_err(|_| self.core.fail(MALFORMED))?
                    .0
                    != 0
                {
                    self.core.count(1);
                }
                self.core.remove(at, input)?;
                walk.fields(core::slice::from_ref(description), input, level, self)
            }
            (Direction::Up, [sound, duration, range, description]) => {
                walk.fields(&[*sound, *duration, *range], input, level, self)?;
                let at = self.core.field(input, input)?;
                self.core.insert(&at, &0u8)?;
                walk.fields(core::slice::from_ref(description), input, level, self)
            }
            _ => Err(self.core.fail(TranslateError::Internal)),
        }
    }

    fn consume_effects(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        for field in *fields {
            match effect_cases(walk, field) {
                Some(cases) => self.effect_list(walk, cases, input, level)?,
                None => walk.fields(core::slice::from_ref(field), input, level, self)?,
            }
        }
        Ok(())
    }

    fn effect_list(
        &mut self,
        walk: WireCheck<'_>,
        cases: &[NodeId],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let inner = level.saturating_add(1);
        for _ in 0..self.read_count(input)? {
            let kind = usize::try_from(self.read_count(input)?)
                .map_err(|_| self.core.fail(TranslateError::Internal))?;
            let case = cases.get(kind).ok_or_else(|| self.core.fail(malformed()))?;
            match walk.node(*case) {
                Some(Shape::Record { fields, .. }) if is_teleport(fields) => {
                    self.teleport(walk, fields, input, inner)?;
                }
                _ => walk.value(*case, input, inner, self)?,
            }
        }
        Ok(())
    }

    fn teleport(
        &mut self,
        walk: WireCheck<'_>,
        fields: &[Field],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.hop == Direction::Up {
            let at = *input;
            walk.fields(fields, input, level, &mut CheckOnly)?;
            let teleport = self.core.field(at, input)?;
            return self
                .core
                .replace(at, input, &(RawBytes(teleport.bytes()), 1u8))
                .map(drop);
        }
        let Some((diameter, particles)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.fields(core::slice::from_ref(diameter), input, level, self)?;
        let at = *input;
        walk.fields(particles, input, level, &mut CheckOnly)?;
        if at.first() == Some(&0) {
            self.core.count(1);
        }
        self.core.remove(at, input)
    }

    fn potion_predicate(&mut self, id: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let mut after = token.rest;
        let span =
            mcrs_minecraft_nbt::split_wire(&mut after).map_err(|_| self.core.fail(malformed()))?;
        if self.hop == Direction::Up {
            let (tag, payload) = match span.split_first() {
                Some((&tag, payload)) if tag == STRING_ID || tag == LIST_ID => (tag, payload),
                _ => return Err(self.core.fail(malformed())),
            };
            let name = u16::try_from(POTIONS.len())
                .map_err(|_| self.core.fail(TranslateError::Internal))?;
            let compound = (
                (COMPOUND_ID, tag, name),
                RawBytes(POTIONS),
                RawBytes(payload),
                END_ID,
            );
            self.core.replace(token.rest, after, &compound)?;
            return Ok(Patch::Keep(id));
        }
        match potions(span) {
            Err(()) => return Err(self.core.fail(malformed())),
            Ok(PotionPredicate {
                potions: Some((tag, payload)),
                effects,
            }) => {
                let predicate = self.core.replace(token.rest, after, &tag)?;
                self.core.insert(&predicate, &RawBytes(payload))?;
                if effects {
                    self.core.count(1);
                }
            }
            Ok(PotionPredicate { potions: None, .. }) => return Ok(Patch::Drop(id)),
        }
        Ok(Patch::Keep(id))
    }

    fn newer_forms_up_at(&mut self, nbt: Token<'a>) -> Result<(), ShapeError> {
        let len = nbt.at.len().saturating_sub(nbt.rest.len());
        let span = nbt.at.get(..len).unwrap_or_default();
        let holds = |key: &[u8]| span.windows(key.len()).any(|window| window == key);
        if !NEWER_FORM_KEYS.iter().any(|key| holds(key)) {
            return Ok(());
        }
        let mut tag = self.core.saved_tag(nbt)?;
        if body::newer_forms_up(&mut tag).changed {
            self.core.replace(nbt.at, nbt.rest, &tag)?;
        }
        Ok(())
    }

    fn floor_use_duration(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        let (bytes, rest) = input
            .split_first_chunk::<4>()
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if f32::from_be_bytes(*bytes) == 0.0 {
            self.core
                .replace(at, input, &RawBytes(&MIN_USE_SECONDS.to_be_bytes()))?;
            self.core.count(1);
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
        self.core.entry(table, id, form, token)
    }

    fn predicate(
        &mut self,
        id: i32,
        _start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        if self.core.predicate_key(id) == Some(DataComponentPredicateType::PotionContents) {
            return self.potion_predicate(id, token);
        }
        self.core.predicate(id, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.core.retarget_component(raw, token)
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some() || self.core.filters_debug_stick(component)
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.core.filters_debug_stick(component) {
            return self
                .core
                .debug_stick(&body::HOVERS, walk, root, input, level);
        }
        match (self.special(component), self.hop) {
            (Some(Special::PotDecorations), Direction::Down) => self.pots(walk, root, input, level),
            (Some(Special::PotDecorations), Direction::Up) => self.pots_up(input),
            (Some(Special::Trim), _) => self.trim(walk, root, input, level),
            (Some(Special::TrimMaterial), _) => self.provided_material(walk, root, input, level),
            (Some(Special::Instrument), _) => self.instrument(walk, root, input, level),
            (Some(Special::ConsumeEffects), _) => self.consume_effects(walk, root, input, level),
            (Some(Special::MapDecorations), _) => {
                self.core.rewrite_nbt(walk, root, input, level, |compound| {
                    body::map_decorations(compound);
                    0
                })
            }
            (Some(Special::NbtData), Direction::Up) => {
                self.core.rewrite_nbt(walk, root, input, level, |compound| {
                    block_entity::up(compound);
                    0
                })
            }
            (Some(Special::NbtData), Direction::Down) => {
                self.core
                    .rewrite_nbt(walk, root, input, level, block_entity::down)
            }
            (Some(Special::Bees), _) => self.bees(walk, root, input, level),
            (Some(Special::Holder), _) => self.core.holder(walk, root, input, level),
            (None, _) => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        match self.hop {
            Direction::Up => self.newer_forms_up_at(nbt).map(|()| SavedNbt::Kept),
            Direction::Down => self.core.saved_nbt(&body::HOVERS, node, nbt),
        }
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
        match self.hop {
            Direction::Up => self.newer_forms_up_at(token),
            Direction::Down => self.core.text(token),
        }
    }
}

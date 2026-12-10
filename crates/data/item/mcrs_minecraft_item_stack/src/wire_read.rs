use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem;
use core::num::NonZeroU8;

use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_banner_pattern::BannerPattern;
use mcrs_minecraft_item_component::ArgbColor;
use mcrs_minecraft_item_component::AttackAnimation;
use mcrs_minecraft_item_component::AttackRange;
use mcrs_minecraft_item_component::AttributeId;
use mcrs_minecraft_item_component::AttributeModifier;
use mcrs_minecraft_item_component::AttributeModifiers;
use mcrs_minecraft_item_component::BannerLayer;
use mcrs_minecraft_item_component::BannerPatternId;
use mcrs_minecraft_item_component::BannerPatterns;
use mcrs_minecraft_item_component::BeeOccupant;
use mcrs_minecraft_item_component::Bees;
use mcrs_minecraft_item_component::BlockId;
use mcrs_minecraft_item_component::BlockSet;
use mcrs_minecraft_item_component::BlockState;
use mcrs_minecraft_item_component::BlockStateProperty;
use mcrs_minecraft_item_component::BlockTagId;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::BundleContents;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::Container;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::CustomData;
use mcrs_minecraft_item_component::CustomModelData;
use mcrs_minecraft_item_component::CustomName;
use mcrs_minecraft_item_component::Damage;
use mcrs_minecraft_item_component::DimensionPos;
use mcrs_minecraft_item_component::DyeColor;
use mcrs_minecraft_item_component::DyedColor;
use mcrs_minecraft_item_component::EffectInstance;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::EnchantmentId;
use mcrs_minecraft_item_component::EnchantmentLevel;
use mcrs_minecraft_item_component::Enchantments;
use mcrs_minecraft_item_component::EntityData;
use mcrs_minecraft_item_component::EntityTypeId;
use mcrs_minecraft_item_component::EntityTypeSet;
use mcrs_minecraft_item_component::EntityTypeTagId;
use mcrs_minecraft_item_component::Equippable;
use mcrs_minecraft_item_component::EquippableSlot;
use mcrs_minecraft_item_component::FireworkExplosion;
use mcrs_minecraft_item_component::FireworkShape;
use mcrs_minecraft_item_component::Fireworks;
use mcrs_minecraft_item_component::Food;
use mcrs_minecraft_item_component::Identifier;
use mcrs_minecraft_item_component::InlineInstrument;
use mcrs_minecraft_item_component::Instrument;
use mcrs_minecraft_item_component::InstrumentId;
use mcrs_minecraft_item_component::InteractAnimation;
use mcrs_minecraft_item_component::ItemModel;
use mcrs_minecraft_item_component::ItemName;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::LodestoneTracker;
use mcrs_minecraft_item_component::Lore;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::MaxDamage;
use mcrs_minecraft_item_component::MaxStackSize;
use mcrs_minecraft_item_component::MobEffectId;
use mcrs_minecraft_item_component::ModifierDisplay;
use mcrs_minecraft_item_component::OminousBottleAmplifier;
use mcrs_minecraft_item_component::PaintingVariant;
use mcrs_minecraft_item_component::PaintingVariantId;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::PiercingWeapon;
use mcrs_minecraft_item_component::PotionContents;
use mcrs_minecraft_item_component::PotionId;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_item_component::Rarity;
use mcrs_minecraft_item_component::RegistryValue;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component::SlotGroup;
use mcrs_minecraft_item_component::SoundEventId;
use mcrs_minecraft_item_component::SoundEventRef;
use mcrs_minecraft_item_component::StewEffect;
use mcrs_minecraft_item_component::StoredEnchantments;
use mcrs_minecraft_item_component::SuspiciousStewEffects;
use mcrs_minecraft_item_component::SwingAnimation;
use mcrs_minecraft_item_component::SwingKind;
use mcrs_minecraft_item_component::Tool;
use mcrs_minecraft_item_component::ToolRule;
use mcrs_minecraft_item_component::TooltipDisplay;
use mcrs_minecraft_item_component::Trim;
use mcrs_minecraft_item_component::TrimMaterialId;
use mcrs_minecraft_item_component::TrimPatternId;
use mcrs_minecraft_item_component::Unbreakable;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_sound::{SoundEventValue, SoundRange};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_trim::TrimMaterial;
use mcrs_minecraft_trim::TrimPattern;
use mcrs_minecraft_wire::Decode;
use mcrs_voxel::BlockPos;

use crate::WireError;
use crate::entries::Entries;
use crate::is_air::is_air;
use crate::nbt_level::LIST_TEMPLATE_LEVELS;
use crate::nbt_level::SLOT_TEMPLATE_LEVELS;
use crate::nbt_level::STACK_LEVEL;
use crate::prefixed_value::prefixed_value;
use crate::saved;
use crate::split_nbt::split_nbt;
use crate::var_int::length;
use crate::var_int::read_var_int;
use crate::wire_marker::WIRE_DISPLAY_DEFAULT;
use crate::wire_marker::WIRE_DISPLAY_HIDDEN;
use crate::wire_marker::WIRE_DISPLAY_OVERRIDE;
use crate::wire_marker::WIRE_HOLDER_SET_TAG;
use crate::wire_marker::WIRE_INLINE_VALUE;
use crate::wire_text::read_text;
use mcrs_minecraft_item_shape as item_shape;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;

pub(crate) fn read_patch<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    entries: Entries,
    depth: u32,
    stack: &mut ItemTemplate,
) -> Result<(), WireError> {
    let values = length(input)?;
    let removals = length(input)?;
    for _ in 0..values {
        let component = read_type(input, names)?;
        match entries {
            Entries::Bare => read_bare_value(input, names, &component, depth),
            Entries::LengthPrefixed => read_prefixed_value(input, names, &component),
        }
        .and_then(|entry| put_new(stack, entry, component.id))?;
    }
    read_removals(input, names, removals, stack)
}

#[inline(never)]
fn read_removals<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    removals: usize,
    stack: &mut ItemTemplate,
) -> Result<(), WireError> {
    for _ in 0..removals {
        let component = read_type(input, names)?;
        let entry = match component.builtin {
            Some(key) => PatchEntry::Removal(key),
            None => PatchEntry::UndecodedRemoval(component.name.to_buf()),
        };
        put_new(stack, entry, component.id)?;
    }
    Ok(())
}

struct TypeRef<'names> {
    id: ComponentType,
    name: ResourceLocation<'names>,
    builtin: Option<BuiltinKey>,
}

fn read_type<'names, L: NameLookup>(
    input: &mut &[u8],
    names: &'names L,
) -> Result<TypeRef<'names>, WireError> {
    let raw = read_var_int(input, WireError::of_frame)?;
    let id = u16::try_from(raw).map_err(|_| WireError::UnknownComponentType(raw))?;
    let name = names
        .name(NameTable::DataComponentType, id)
        .ok_or(WireError::UnknownComponentType(raw))?;
    Ok(TypeRef {
        id: ComponentType(id),
        name,
        builtin: BuiltinKey::from_location(name),
    })
}

fn read_bare_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: &TypeRef<'_>,
    depth: u32,
) -> Result<PatchEntry, WireError> {
    match component.builtin {
        Some(key) => read_value_at(key, input, names, depth).map(PatchEntry::Value),
        None => read_shaped_value(input, names, component.id, depth),
    }
}

fn read_prefixed_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: &TypeRef<'_>,
) -> Result<PatchEntry, WireError> {
    prefixed_value(input, component.id, |value| match component.builtin {
        Some(key) => read_value_at(key, value, names, STACK_LEVEL).map(PatchEntry::Value),
        None => read_shaped_value(value, names, component.id, STACK_LEVEL),
    })
}

fn read_shaped_value<L: NameLookup>(
    input: &mut &[u8],
    names: &L,
    component: ComponentType,
    depth: u32,
) -> Result<PatchEntry, WireError> {
    let mut value = Vec::new();
    item_shape::read_wire(
        &SHAPES,
        component,
        input,
        depth.saturating_add(2),
        names,
        &mut value,
    )
    .map_err(WireError::of_shape)?;
    Ok(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        component, None, value,
    )))
}

fn put_new(
    stack: &mut ItemTemplate,
    entry: PatchEntry,
    component: ComponentType,
) -> Result<(), WireError> {
    let before = stack.patch().len();
    stack.put_entry(entry);
    if stack.patch().len() == before {
        return Err(WireError::RepeatedComponentType(component));
    }
    Ok(())
}

pub(crate) fn read_value_at<L: NameLookup>(
    component: BuiltinKey,
    input: &mut &[u8],
    names: &L,
    depth: u32,
) -> Result<Builtin, WireError> {
    let reader = Reader {
        component,
        names,
        depth,
    };
    match component {
        BuiltinKey::ChargedProjectiles => reader
            .list_templates(input, ChargedProjectiles::MAX_PROJECTILES)
            .map(|stacks| Builtin::ChargedProjectiles(ChargedProjectiles(stacks))),
        BuiltinKey::BundleContents => reader
            .list_templates(input, usize::MAX)
            .map(|stacks| Builtin::BundleContents(BundleContents(stacks))),
        BuiltinKey::Container => reader.container(input).map(Builtin::Container),
        _ => read_flat_value(&reader, input),
    }
}

#[inline(never)]
fn read_flat_value<L: NameLookup>(
    reader: &Reader<'_, L>,
    input: &mut &[u8],
) -> Result<Builtin, WireError> {
    let component = reader.component;
    Ok(match component {
        BuiltinKey::MaxStackSize => Builtin::MaxStackSize(MaxStackSize(reader.var_int(input)?)),
        BuiltinKey::MaxDamage => Builtin::MaxDamage(MaxDamage(reader.var_int(input)?)),
        BuiltinKey::Damage => Builtin::Damage(Damage(reader.var_int(input)?)),
        BuiltinKey::RepairCost => Builtin::RepairCost(RepairCost(reader.var_int(input)?)),
        BuiltinKey::MapId => Builtin::MapId(MapId(reader.var_int(input)?)),
        BuiltinKey::MapDecorations => reader.saved_form_as_nbt(input)?,
        BuiltinKey::Profile => Builtin::Profile(
            Profile::decode(input).map_err(|error| WireError::of_value(&error, component))?,
        ),
        BuiltinKey::Unbreakable => Builtin::Unbreakable(Unbreakable),
        BuiltinKey::ItemModel => {
            Builtin::ItemModel(ItemModel::new(reader.identifier(input)?.to_buf()))
        }
        BuiltinKey::Rarity => Builtin::Rarity(reader.list_entry(input, &Rarity::ALL)?),
        BuiltinKey::Enchantments => Builtin::Enchantments(reader.enchantments(input)?),
        BuiltinKey::StoredEnchantments => {
            Builtin::StoredEnchantments(StoredEnchantments(reader.enchantments(input)?))
        }
        BuiltinKey::PaintingVariant => Builtin::PaintingVariant(reader.painting_variant(input)?),
        BuiltinKey::AttributeModifiers => {
            Builtin::AttributeModifiers(reader.attribute_modifiers(input)?)
        }
        BuiltinKey::TooltipDisplay => Builtin::TooltipDisplay(reader.tooltip_display(input)?),
        BuiltinKey::Food => Builtin::Food(Food {
            nutrition: reader.var_int(input)?,
            saturation: f32::from_be_bytes(reader.bytes(input)?),
            can_always_eat: reader.boolean(input)?,
        }),
        BuiltinKey::Tool => Builtin::Tool(reader.tool(input)?),
        BuiltinKey::Equippable => Builtin::Equippable(reader.equippable(input)?),
        BuiltinKey::AttackRange => Builtin::AttackRange(reader.attack_range(input)?),
        BuiltinKey::PiercingWeapon => Builtin::PiercingWeapon(reader.piercing_weapon(input)?),
        BuiltinKey::AttackAnimation => {
            Builtin::AttackAnimation(AttackAnimation(reader.swing_animation(input)?))
        }
        BuiltinKey::InteractAnimation => {
            Builtin::InteractAnimation(InteractAnimation(reader.swing_animation(input)?))
        }
        BuiltinKey::CustomName => Builtin::CustomName(CustomName(read_text(input, component)?)),
        BuiltinKey::ItemName => Builtin::ItemName(ItemName(read_text(input, component)?)),
        BuiltinKey::Lore => Builtin::Lore(reader.lore(input)?),
        BuiltinKey::DyedColor => Builtin::DyedColor(DyedColor(reader.color(input)?)),
        BuiltinKey::CustomModelData => Builtin::CustomModelData(CustomModelData {
            floats: reader.list(input, |reader, input| {
                Ok(f32::from_be_bytes(reader.bytes(input)?))
            })?,
            flags: reader.list(input, Reader::boolean)?,
            strings: reader.list(input, Reader::string)?,
            colors: reader.list(input, Reader::color)?,
        }),
        BuiltinKey::EnchantmentGlintOverride => {
            Builtin::EnchantmentGlintOverride(EnchantmentGlintOverride(reader.boolean(input)?))
        }
        BuiltinKey::BlockState => Builtin::BlockState(reader.block_state(input)?),
        BuiltinKey::LodestoneTracker => Builtin::LodestoneTracker(LodestoneTracker {
            target: reader.optional(input, Reader::global_pos)?,
            tracked: reader.boolean(input)?,
        }),
        BuiltinKey::Trim => Builtin::Trim(reader.trim(input)?),
        BuiltinKey::PotionContents => Builtin::PotionContents(reader.potion_contents(input)?),
        BuiltinKey::CustomData => Builtin::CustomData(CustomData(reader.custom_data(input)?)),
        BuiltinKey::SuspiciousStewEffects => Builtin::SuspiciousStewEffects(SuspiciousStewEffects(
            reader.list(input, |reader, input| {
                Ok(StewEffect {
                    effect: MobEffectId(reader.known_id(input, NameTable::MobEffect)?),
                    duration: reader.var_int(input)?,
                })
            })?,
        )),
        BuiltinKey::OminousBottleAmplifier => {
            Builtin::OminousBottleAmplifier(OminousBottleAmplifier(reader.var_int(input)?))
        }
        BuiltinKey::Instrument => Builtin::Instrument(Instrument(reader.instrument(input)?)),
        BuiltinKey::ChargedProjectiles | BuiltinKey::BundleContents | BuiltinKey::Container => {
            return read_value_at(component, input, reader.names, reader.depth);
        }
        BuiltinKey::FireworkExplosion => {
            Builtin::FireworkExplosion(reader.firework_explosion(input)?)
        }
        BuiltinKey::Fireworks => Builtin::Fireworks(Fireworks {
            flight_duration: u8::try_from(reader.var_int(input)?)
                .map_err(|_| WireError::OutOfRange(component))?,
            explosions: reader.limited_list(
                input,
                Fireworks::MAX_EXPLOSIONS,
                Reader::firework_explosion,
            )?,
        }),
        BuiltinKey::BannerPatterns => {
            Builtin::BannerPatterns(BannerPatterns(reader.list(input, Reader::banner_layer)?))
        }
        BuiltinKey::Bees => Builtin::Bees(Bees(reader.list(input, Reader::bee)?)),
        BuiltinKey::ContainerLoot => reader.saved_form_as_nbt(input)?,
    })
}

struct Reader<'names, L> {
    component: BuiltinKey,
    names: &'names L,
    depth: u32,
}

impl<L: NameLookup> Reader<'_, L> {
    fn bad(&self) -> WireError {
        WireError::BadValue(self.component)
    }

    fn var_int(&self, input: &mut &[u8]) -> Result<i32, WireError> {
        read_var_int(input, |error| WireError::of_value(error, self.component))
    }

    fn length(&self, input: &mut &[u8]) -> Result<usize, WireError> {
        usize::try_from(self.var_int(input)?).map_err(|_| self.bad())
    }

    fn id(&self, input: &mut &[u8], table: NameTable) -> Result<u16, WireError> {
        u16::try_from(self.var_int(input)?).map_err(|_| WireError::UnknownEntry {
            component: self.component,
            table,
        })
    }

    fn known_id(&self, input: &mut &[u8], table: NameTable) -> Result<u16, WireError> {
        let id = self.var_int(input)?;
        self.named_id(id, table)
    }

    fn list_entry<T: Copy>(&self, input: &mut &[u8], list: &[T]) -> Result<T, WireError> {
        let id = self.var_int(input)?;
        usize::try_from(id)
            .ok()
            .and_then(|index| list.get(index).copied())
            .ok_or(self.bad())
    }

    fn bytes<const N: usize>(&self, input: &mut &[u8]) -> Result<[u8; N], WireError> {
        let (bytes, rest) = input
            .split_first_chunk::<N>()
            .ok_or(WireError::UnexpectedEnd)?;
        *input = rest;
        Ok(*bytes)
    }

    fn float(&self, input: &mut &[u8]) -> Result<f32, WireError> {
        Ok(f32::from_be_bytes(self.bytes(input)?))
    }

    fn boolean(&self, input: &mut &[u8]) -> Result<bool, WireError> {
        match self.bytes(input)? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(self.bad()),
        }
    }

    fn identifier<'input>(
        &self,
        input: &mut &'input [u8],
    ) -> Result<ResourceLocation<'input>, WireError> {
        ResourceLocation::decode(input).map_err(|error| WireError::of_value(&error, self.component))
    }

    fn saved_form_as_nbt(&self, input: &mut &[u8]) -> Result<Builtin, WireError> {
        let mut bytes = split_nbt(input, self.component)?;
        let tag = mcrs_minecraft_nbt::without_nbt_budget(|| NbtTag::decode(&mut bytes))
            .map_err(|error| WireError::of_value(&error, self.component))?;
        saved::read_value(self.component, &tag, self.names)
            .map_err(|error| WireError::of_saved(error, self.component))
    }

    fn painting_variant(&self, input: &mut &[u8]) -> Result<PaintingVariant, WireError> {
        let id = self.registry_form(input, NameTable::PaintingVariant)?;
        Ok(PaintingVariant(PaintingVariantId(id.ok_or(self.bad())?)))
    }

    fn container(&self, input: &mut &[u8]) -> Result<Container, WireError> {
        let slots = self.templates(input, Container::MAX_SLOTS, |reader, input| {
            reader.optional(input, |reader, input| {
                reader.template(input, SLOT_TEMPLATE_LEVELS)
            })
        })?;
        Container::new(slots).ok_or(WireError::OutOfRange(self.component))
    }

    fn enchantments(&self, input: &mut &[u8]) -> Result<Enchantments, WireError> {
        let count = self.length(input)?;
        let mut entries: Vec<EnchantmentLevel> = Vec::with_capacity(count.min(input.len()));
        for _ in 0..count {
            let enchantment = EnchantmentId(self.known_id(input, NameTable::Enchantment)?);
            let level = u8::try_from(self.var_int(input)?).map_err(|_| self.bad())?;
            let level = NonZeroU8::new(level).ok_or(WireError::OutOfRange(self.component))?;
            match entries
                .iter_mut()
                .find(|entry| entry.enchantment == enchantment)
            {
                Some(entry) => entry.level = level,
                None => entries.push(EnchantmentLevel { enchantment, level }),
            }
        }
        Enchantments::new(entries).ok_or(self.bad())
    }

    fn lore(&self, input: &mut &[u8]) -> Result<Lore, WireError> {
        let count = self.length(input)?;
        if count > Lore::MAX_LINES {
            return Err(WireError::OutOfRange(self.component));
        }
        let mut lines: Vec<Text> = Vec::with_capacity(count);
        for _ in 0..count {
            lines.push(read_text(input, self.component)?);
        }
        Ok(Lore {
            lines: Cow::Owned(lines),
        })
    }

    fn attribute_modifiers(&self, input: &mut &[u8]) -> Result<AttributeModifiers, WireError> {
        let count = self.length(input)?;
        let mut modifiers: Vec<AttributeModifier> = Vec::with_capacity(count.min(input.len()));
        for _ in 0..count {
            let attribute = AttributeId(self.id(input, NameTable::Attribute)?);
            let id = self.identifier(input)?.to_buf();
            let amount = f64::from_be_bytes(self.bytes(input)?);
            let operation = u8::try_from(self.var_int(input)?)
                .ok()
                .and_then(|operation| ModifierOperation::try_from(operation).ok())
                .ok_or(self.bad())?;
            let mut modifier = AttributeModifier::new(attribute, id, amount, operation);
            modifier.slot = self.list_entry(input, &SlotGroup::ALL)?;
            modifier.display = match self.var_int(input)? {
                WIRE_DISPLAY_DEFAULT => ModifierDisplay::Default,
                WIRE_DISPLAY_HIDDEN => ModifierDisplay::Hidden,
                WIRE_DISPLAY_OVERRIDE => {
                    ModifierDisplay::Override(read_text(input, self.component)?)
                }
                _ => return Err(self.bad()),
            };
            modifiers.push(modifier);
        }
        Ok(AttributeModifiers {
            modifiers: Cow::Owned(modifiers),
        })
    }

    fn tooltip_display(&self, input: &mut &[u8]) -> Result<TooltipDisplay, WireError> {
        let hide_tooltip = self.boolean(input)?;
        let count = self.length(input)?;
        let mut hidden: Vec<ComponentType> = Vec::with_capacity(count.min(input.len()));
        for _ in 0..count {
            hidden.push(ComponentType(self.id(input, NameTable::DataComponentType)?));
        }
        Ok(TooltipDisplay::new(hide_tooltip, hidden))
    }

    fn tool(&self, input: &mut &[u8]) -> Result<Tool, WireError> {
        let count = self.length(input)?;
        let mut rules: Vec<ToolRule> = Vec::with_capacity(count.min(input.len()));
        for _ in 0..count {
            rules.push(self.tool_rule(input)?);
        }
        Ok(Tool {
            rules: Cow::Owned(rules),
            default_mining_speed: f32::from_be_bytes(self.bytes(input)?),
            damage_per_block: self.var_int(input)?,
            can_destroy_blocks_in_creative: self.boolean(input)?,
        })
    }

    fn tool_rule(&self, input: &mut &[u8]) -> Result<ToolRule, WireError> {
        let mut rule = ToolRule::new(self.block_set(input)?);
        if self.boolean(input)? {
            rule = rule
                .with_speed(f32::from_be_bytes(self.bytes(input)?))
                .ok_or(WireError::OutOfRange(self.component))?;
        }
        if self.boolean(input)? {
            rule.correct_for_drops = Some(self.boolean(input)?);
        }
        Ok(rule)
    }

    fn block_set(&self, input: &mut &[u8]) -> Result<BlockSet, WireError> {
        let form = self.var_int(input)?;
        if form == WIRE_HOLDER_SET_TAG {
            let name = self.identifier(input)?;
            let block_tag =
                self.names
                    .tag_id(NameTable::Block, name)
                    .ok_or(WireError::UnknownTag {
                        component: self.component,
                        table: NameTable::Block,
                    })?;
            return Ok(BlockSet::Tag(BlockTagId(block_tag)));
        }
        let count = usize::try_from(form)
            .ok()
            .and_then(|form| form.checked_sub(1))
            .ok_or(self.bad())?;
        let mut blocks: Vec<BlockId> = Vec::with_capacity(count.min(input.len()));
        for _ in 0..count {
            blocks.push(BlockId(self.id(input, NameTable::Block)?));
        }
        Ok(BlockSet::Blocks(Cow::Owned(blocks)))
    }

    fn equippable(&self, input: &mut &[u8]) -> Result<Equippable, WireError> {
        let mut equippable = Equippable::new(self.list_entry(input, &EquippableSlot::ALL)?);
        equippable.equip_sound = self.optional(input, Self::sound_event)?;
        equippable.asset_id = self
            .optional(input, Self::identifier_buf)?
            .map(Identifier::Owned);
        equippable.camera_overlay = self
            .optional(input, Self::identifier_buf)?
            .map(Identifier::Owned);
        equippable.allowed_entities = self.optional(input, Self::entity_type_set)?;
        equippable.dispensable = self.boolean(input)?;
        equippable.swappable = self.boolean(input)?;
        equippable.damage_on_hurt = self.boolean(input)?;
        equippable.equip_on_interact = self.boolean(input)?;
        equippable.can_be_sheared = self.boolean(input)?;
        equippable.shearing_sound = self.optional(input, Self::sound_event)?;
        Ok(equippable)
    }

    fn optional<T>(
        &self,
        input: &mut &[u8],
        read: impl FnOnce(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Option<T>, WireError> {
        if self.boolean(input)? {
            read(self, input).map(Some)
        } else {
            Ok(None)
        }
    }

    fn identifier_buf(&self, input: &mut &[u8]) -> Result<ResourceLocationBuf, WireError> {
        Ok(self.identifier(input)?.to_buf())
    }

    fn attack_range(&self, input: &mut &[u8]) -> Result<AttackRange, WireError> {
        Ok(AttackRange {
            min_reach: self.float(input)?,
            max_reach: self.float(input)?,
            min_creative_reach: self.float(input)?,
            max_creative_reach: self.float(input)?,
            hitbox_margin: self.float(input)?,
            mob_factor: self.float(input)?,
        })
    }

    fn piercing_weapon(&self, input: &mut &[u8]) -> Result<PiercingWeapon, WireError> {
        let deals_knockback = self.boolean(input)?;
        let dismounts = self.boolean(input)?;
        let sound = self.optional(input, Self::sound_event)?;
        let hit_sound = self.optional(input, Self::sound_event)?;
        Ok(PiercingWeapon {
            deals_knockback,
            dismounts,
            sound,
            hit_sound,
        })
    }

    fn swing_animation(&self, input: &mut &[u8]) -> Result<SwingAnimation, WireError> {
        let kind = self.list_entry(input, &SwingKind::ALL)?;
        let duration = self.var_int(input)?;
        Ok(SwingAnimation { kind, duration })
    }

    fn named_id(&self, id: i32, table: NameTable) -> Result<u16, WireError> {
        u16::try_from(id)
            .ok()
            .filter(|id| self.names.name(table, *id).is_some())
            .ok_or(WireError::UnknownEntry {
                component: self.component,
                table,
            })
    }

    fn sound_event(&self, input: &mut &[u8]) -> Result<SoundEventRef, WireError> {
        let Some(id) = self.registry_form(input, NameTable::SoundEvent)? else {
            let sound_id = self.identifier_buf(input)?;
            let range = self.optional(input, |reader, input| {
                Ok(f32::from_be_bytes(reader.bytes(input)?))
            })?;
            return Ok(SoundEventRef::Inline(SoundEventValue {
                sound_id,
                range: SoundRange(range),
            }));
        };
        Ok(SoundEventRef::Reference(SoundEventId(id)))
    }

    fn entity_type_set(&self, input: &mut &[u8]) -> Result<EntityTypeSet, WireError> {
        let form = self.var_int(input)?;
        if form == WIRE_HOLDER_SET_TAG {
            let name = self.identifier(input)?;
            let entity_tag =
                self.names
                    .tag_id(NameTable::EntityType, name)
                    .ok_or(WireError::UnknownTag {
                        component: self.component,
                        table: NameTable::EntityType,
                    })?;
            return Ok(EntityTypeSet::Tag(EntityTypeTagId(entity_tag)));
        }
        let count = usize::try_from(form)
            .ok()
            .and_then(|form| form.checked_sub(1))
            .ok_or(self.bad())?;
        let mut entity_types: Vec<EntityTypeId> = Vec::with_capacity(count.min(input.len()));
        for _ in 0..count {
            let id = self.var_int(input)?;
            entity_types.push(EntityTypeId(self.named_id(id, NameTable::EntityType)?));
        }
        Ok(EntityTypeSet::EntityTypes(Cow::Owned(entity_types)))
    }

    fn color(&self, input: &mut &[u8]) -> Result<ArgbColor, WireError> {
        Ok(ArgbColor(i32::from_be_bytes(self.bytes(input)?)))
    }

    fn string(&self, input: &mut &[u8]) -> Result<String, WireError> {
        String::decode(input).map_err(|error| WireError::of_value(&error, self.component))
    }

    fn list<T>(
        &self,
        input: &mut &[u8],
        read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        let count = self.length(input)?;
        let budget = input.len() / mem::size_of::<T>().max(1);
        self.elements(input, count, Vec::with_capacity(count.min(budget)), read)
    }

    fn templates<T>(
        &self,
        input: &mut &[u8],
        max: usize,
        read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        let count = self.length(input)?;
        if count > max {
            return Err(WireError::OutOfRange(self.component));
        }
        self.elements(input, count, Vec::new(), read)
    }

    fn elements<T>(
        &self,
        input: &mut &[u8],
        count: usize,
        mut values: Vec<T>,
        mut read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        for _ in 0..count {
            values.push(read(self, input)?);
        }
        Ok(values)
    }

    fn limited_list<T>(
        &self,
        input: &mut &[u8],
        max: usize,
        read: impl FnMut(&Self, &mut &[u8]) -> Result<T, WireError>,
    ) -> Result<Vec<T>, WireError> {
        let mut peek = *input;
        if self.length(&mut peek)? > max {
            return Err(WireError::OutOfRange(self.component));
        }
        self.list(input, read)
    }

    fn list_templates(
        &self,
        input: &mut &[u8],
        max: usize,
    ) -> Result<Vec<ItemTemplate>, WireError> {
        self.templates(input, max, |reader, input| {
            reader.template(input, LIST_TEMPLATE_LEVELS)
        })
    }

    fn template(&self, input: &mut &[u8], levels: u32) -> Result<ItemTemplate, WireError> {
        let depth = self.depth.saturating_add(levels);
        if depth > MAX_DEPTH {
            return Err(WireError::TooDeep);
        }
        let kind = u16::try_from(self.var_int(input)?).map_err(|_| WireError::UnknownItem)?;
        let item = self
            .names
            .name(NameTable::Item, kind)
            .ok_or(WireError::UnknownItem)?;
        let air = is_air(item);
        let count = self.var_int(input)?;
        let mut stack = ItemTemplate::new(Kind(kind), Count::ONE);
        read_patch(input, self.names, Entries::Bare, depth, &mut stack)?;
        if air {
            return Err(WireError::EmptyStack);
        }
        stack.count = match u8::try_from(count) {
            Ok(0) => return Err(WireError::EmptyStack),
            Ok(count) => Count::new(count).ok_or(WireError::CountOutOfRange)?,
            Err(_) if count < 0 => return Err(self.bad()),
            Err(_) => return Err(WireError::CountOutOfRange),
        };
        Ok(stack)
    }

    fn firework_explosion(&self, input: &mut &[u8]) -> Result<FireworkExplosion, WireError> {
        let int = |reader: &Self, input: &mut &[u8]| Ok(i32::from_be_bytes(reader.bytes(input)?));
        Ok(FireworkExplosion {
            shape: self.list_entry(input, &FireworkShape::ALL)?,
            colors: self.list(input, int)?,
            fade_colors: self.list(input, int)?,
            has_trail: self.boolean(input)?,
            has_twinkle: self.boolean(input)?,
        })
    }

    fn banner_layer(&self, input: &mut &[u8]) -> Result<BannerLayer, WireError> {
        let pattern = match self.registry_form(input, NameTable::BannerPattern)? {
            Some(id) => RegistryValue::Reference(BannerPatternId(id)),
            None => RegistryValue::Inline(BannerPattern {
                asset_id: self.identifier_buf(input)?,
                translation_key: self.string(input)?,
            }),
        };
        Ok(BannerLayer {
            pattern,
            color: self.list_entry(input, &DyeColor::ALL)?,
        })
    }

    fn bee(&self, input: &mut &[u8]) -> Result<BeeOccupant, WireError> {
        let entity_type = EntityTypeId(self.known_id(input, NameTable::EntityType)?);
        Ok(BeeOccupant {
            entity_data: EntityData::new(entity_type, self.custom_data(input)?),
            ticks_in_hive: self.var_int(input)?,
            min_ticks_in_hive: self.var_int(input)?,
        })
    }

    fn block_state(&self, input: &mut &[u8]) -> Result<BlockState, WireError> {
        let properties = self.list(input, |reader, input| {
            Ok(BlockStateProperty {
                name: reader.string(input)?,
                value: reader.string(input)?,
            })
        })?;
        Ok(BlockState::new(properties))
    }

    fn global_pos(&self, input: &mut &[u8]) -> Result<DimensionPos, WireError> {
        let dimension = self.identifier_buf(input)?;
        let pos =
            BlockPos::decode(input).map_err(|error| WireError::of_value(&error, self.component))?;
        Ok(DimensionPos::new(dimension, pos))
    }

    fn registry_form(&self, input: &mut &[u8], table: NameTable) -> Result<Option<u16>, WireError> {
        let form = self.var_int(input)?;
        if form == WIRE_INLINE_VALUE {
            return Ok(None);
        }
        let id = form
            .checked_sub(1)
            .filter(|id| *id >= 0)
            .ok_or(self.bad())?;
        self.named_id(id, table).map(Some)
    }

    fn trim(&self, input: &mut &[u8]) -> Result<Trim, WireError> {
        let material = match self.registry_form(input, NameTable::TrimMaterial)? {
            Some(id) => RegistryValue::Reference(TrimMaterialId(id)),
            None => RegistryValue::Inline(TrimMaterial {
                palette_id: self.identifier_buf(input)?,
                description: read_text(input, self.component)?,
            }),
        };
        let pattern = match self.registry_form(input, NameTable::TrimPattern)? {
            Some(id) => RegistryValue::Reference(TrimPatternId(id)),
            None => RegistryValue::Inline(TrimPattern {
                asset_id: self.identifier_buf(input)?,
                description: read_text(input, self.component)?,
                decal: self.boolean(input)?,
            }),
        };
        Ok(Trim { material, pattern })
    }

    fn potion_contents(&self, input: &mut &[u8]) -> Result<PotionContents, WireError> {
        Ok(PotionContents {
            potion: self.optional(input, |reader, input| {
                Ok(PotionId(reader.known_id(input, NameTable::Potion)?))
            })?,
            custom_color: self.optional(input, |reader, input| {
                Ok(i32::from_be_bytes(reader.bytes(input)?))
            })?,
            custom_effects: self.list(input, Self::effect_instance)?,
            custom_name: self.optional(input, Self::string)?,
        })
    }

    fn effect_instance(&self, input: &mut &[u8]) -> Result<EffectInstance, WireError> {
        let mut effect =
            EffectInstance::new(MobEffectId(self.known_id(input, NameTable::MobEffect)?));
        self.effect_details(input, &mut effect)?;
        let mut hidden = EffectInstance::new(effect.effect);
        while self.boolean(input)? {
            self.effect_details(input, &mut hidden)?;
        }
        Ok(effect)
    }

    fn effect_details(
        &self,
        input: &mut &[u8],
        effect: &mut EffectInstance,
    ) -> Result<(), WireError> {
        effect.amplifier = u8::try_from(self.var_int(input)?.clamp(0, 255)).unwrap_or(u8::MAX);
        effect.duration = self.var_int(input)?;
        effect.ambient = self.boolean(input)?;
        effect.show_particles = self.boolean(input)?;
        effect.show_icon = self.boolean(input)?;
        Ok(())
    }

    fn custom_data(&self, input: &mut &[u8]) -> Result<NbtCompound, WireError> {
        let mut bytes = mcrs_minecraft_nbt::split_wire(input)
            .map_err(|error| WireError::of_value(&error, self.component))?;
        match mcrs_minecraft_nbt::without_nbt_budget(|| NbtTag::decode(&mut bytes)) {
            Ok(NbtTag::Compound(compound)) => Ok(compound),
            Ok(_) => Err(self.bad()),
            Err(error) => Err(WireError::of_value(&error, self.component)),
        }
    }

    fn instrument(
        &self,
        input: &mut &[u8],
    ) -> Result<RegistryValue<InstrumentId, InlineInstrument>, WireError> {
        if let Some(id) = self.registry_form(input, NameTable::Instrument)? {
            return Ok(RegistryValue::Reference(InstrumentId(id)));
        }
        Ok(RegistryValue::Inline(InlineInstrument {
            sound_event: self.sound_event(input)?,
            use_duration: f32::from_be_bytes(self.bytes(input)?),
            range: f32::from_be_bytes(self.bytes(input)?),
            durability_damage: self.var_int(input)?,
            description: read_text(input, self.component)?,
        }))
    }
}

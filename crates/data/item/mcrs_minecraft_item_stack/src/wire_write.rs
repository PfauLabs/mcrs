use alloc::vec::Vec;

use mcrs_minecraft_item_component::AttackAnimation;
use mcrs_minecraft_item_component::AttributeModifiers;
use mcrs_minecraft_item_component::BannerLayer;
use mcrs_minecraft_item_component::BeeOccupant;
use mcrs_minecraft_item_component::BlockSet;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::Container;
use mcrs_minecraft_item_component::CustomData;
use mcrs_minecraft_item_component::CustomModelData;
use mcrs_minecraft_item_component::CustomName;
use mcrs_minecraft_item_component::Damage;
use mcrs_minecraft_item_component::DyeColor;
use mcrs_minecraft_item_component::DyedColor;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::Enchantments;
use mcrs_minecraft_item_component::EntityTypeSet;
use mcrs_minecraft_item_component::Equippable;
use mcrs_minecraft_item_component::EquippableSlot;
use mcrs_minecraft_item_component::FireworkExplosion;
use mcrs_minecraft_item_component::FireworkShape;
use mcrs_minecraft_item_component::Fireworks;
use mcrs_minecraft_item_component::Identifier;
use mcrs_minecraft_item_component::InlineInstrument;
use mcrs_minecraft_item_component::Instrument;
use mcrs_minecraft_item_component::InstrumentId;
use mcrs_minecraft_item_component::InteractAnimation;
use mcrs_minecraft_item_component::ItemName;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Lore;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::MaxDamage;
use mcrs_minecraft_item_component::MaxStackSize;
use mcrs_minecraft_item_component::ModifierDisplay;
use mcrs_minecraft_item_component::OminousBottleAmplifier;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::PiercingWeapon;
use mcrs_minecraft_item_component::PotionContents;
use mcrs_minecraft_item_component::Rarity;
use mcrs_minecraft_item_component::RegistryValue;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component::SlotGroup;
use mcrs_minecraft_item_component::SoundEventRef;
use mcrs_minecraft_item_component::StoredEnchantments;
use mcrs_minecraft_item_component::SuspiciousStewEffects;
use mcrs_minecraft_item_component::SwingAnimation;
use mcrs_minecraft_item_component::SwingKind;
use mcrs_minecraft_item_component::Tool;
use mcrs_minecraft_item_component::Trim;
use mcrs_minecraft_item_component::Unbreakable;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::Encode;

use crate::WireError;
use crate::entries::Entries;
use crate::fault::Fault;
use crate::is_air::is_air;
use crate::nbt_level::LIST_TEMPLATE_LEVELS;
use crate::nbt_level::SLOT_TEMPLATE_LEVELS;
use crate::saved_form::saved_form;
use crate::tag_sink::TagSink;
use crate::var_int::put_length;
use crate::var_int::put_var_int;
use crate::wire_marker::WIRE_DISPLAY_DEFAULT;
use crate::wire_marker::WIRE_DISPLAY_HIDDEN;
use crate::wire_marker::WIRE_DISPLAY_OVERRIDE;
use crate::wire_marker::WIRE_HOLDER_SET_TAG;
use crate::wire_marker::WIRE_INLINE_VALUE;
use crate::wire_text::write_text;
use mcrs_minecraft_item_shape as item_shape;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;

fn write_enchantments(enchantments: &Enchantments, output: &mut Vec<u8>) -> Result<(), WireError> {
    put_length(output, enchantments.entries().len())?;
    for entry in enchantments.entries() {
        put_var_int(output, i32::from(entry.enchantment.0));
        put_var_int(output, i32::from(entry.level.get()));
    }
    Ok(())
}

fn write_registry_reference(output: &mut Vec<u8>, id: u16) {
    put_var_int(output, i32::from(id) + 1);
}

pub(crate) fn write_patch<L: NameLookup>(
    patch: &[PatchEntry],
    names: &L,
    entries: Entries,
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    if patch
        .iter()
        .any(|entry| matches!(entry, PatchEntry::Undecoded(_)))
    {
        return Err(WireError::SavedValueOnly);
    }
    put_length(output, patch.iter().filter(|entry| is_value(entry)).count())?;
    put_length(
        output,
        patch.iter().filter(|entry| is_removal(entry)).count(),
    )?;
    for entry in patch {
        if is_value(entry) {
            put_var_int(output, type_id(entry, names)?);
            match entries {
                Entries::Bare => write_entry_value(entry, names, depth, output)?,
                Entries::LengthPrefixed => write_prefixed_value(entry, names, depth, output)?,
            }
        }
    }
    for entry in patch {
        if is_removal(entry) {
            put_var_int(output, type_id(entry, names)?);
        }
    }
    Ok(())
}

fn is_value(entry: &PatchEntry) -> bool {
    matches!(entry, PatchEntry::Value(_) | PatchEntry::UndecodedWire(_))
}

fn is_removal(entry: &PatchEntry) -> bool {
    matches!(
        entry,
        PatchEntry::Removal(_) | PatchEntry::UndecodedRemoval(_)
    )
}

fn type_id<L: NameLookup>(entry: &PatchEntry, names: &L) -> Result<i32, WireError> {
    let name = match entry {
        PatchEntry::Value(value) => value.key().location().ok_or(WireError::UnregisteredType)?,
        PatchEntry::Removal(key) => key.location().ok_or(WireError::UnregisteredType)?,
        PatchEntry::UndecodedRemoval(component) => return Ok(i32::from(component.0)),
        PatchEntry::UndecodedWire(value) => return Ok(i32::from(value.component().0)),
        PatchEntry::Undecoded(_) | PatchEntry::Custom(_) => {
            return Err(WireError::UnregisteredType);
        }
    };
    names
        .id(NameTable::DataComponentType, name)
        .map(i32::from)
        .ok_or(WireError::UnregisteredType)
}

fn write_entry_value<L: NameLookup>(
    entry: &PatchEntry,
    names: &L,
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    match entry {
        PatchEntry::Value(value) => write_value(value, names, depth, output),
        PatchEntry::UndecodedWire(value) => {
            item_shape::write_wire(&SHAPES, value.component(), value.bytes(), names, output)
                .map_err(WireError::of_shape)
        }
        _ => Ok(()),
    }
}

fn write_prefixed_value<L: NameLookup>(
    entry: &PatchEntry,
    names: &L,
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let start = output.len();
    write_entry_value(entry, names, depth, output)?;
    let length = output.len().saturating_sub(start);
    let before = output.len();
    put_length(output, length)?;
    let size = output.len().saturating_sub(before);
    if let Some(tail) = output.get_mut(start..) {
        tail.rotate_right(size);
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "one dispatch arm per component wire form"
)]
pub(crate) fn write_value<L: NameLookup>(
    value: &Builtin,
    names: &L,
    depth: u32,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let writer = Writer {
        component: value.key(),
        names,
        depth,
    };
    match value {
        Builtin::MaxStackSize(MaxStackSize(number))
        | Builtin::MaxDamage(MaxDamage(number))
        | Builtin::Damage(Damage(number))
        | Builtin::RepairCost(RepairCost(number))
        | Builtin::MapId(MapId(number)) => put_var_int(output, *number),
        Builtin::Unbreakable(Unbreakable) => {}
        Builtin::ItemModel(model) => writer.identifier(model.get(), output)?,
        Builtin::Rarity(rarity) => writer.list_id(&Rarity::ALL, *rarity, output)?,
        Builtin::Enchantments(enchantments)
        | Builtin::StoredEnchantments(StoredEnchantments(enchantments)) => {
            write_enchantments(enchantments, output)?;
        }
        Builtin::AttributeModifiers(modifiers) => writer.attribute_modifiers(modifiers, output)?,
        Builtin::TooltipDisplay(display) => {
            put_boolean(output, display.hide_tooltip);
            put_length(output, display.hidden_components().len())?;
            for component_type in display.hidden_components() {
                put_var_int(output, i32::from(component_type.0));
            }
        }
        Builtin::Food(food) => {
            put_var_int(output, food.nutrition);
            output.extend_from_slice(&food.saturation.to_be_bytes());
            put_boolean(output, food.can_always_eat);
        }
        Builtin::Tool(tool) => writer.tool(tool, output)?,
        Builtin::Equippable(equippable) => writer.equippable(equippable, output)?,
        Builtin::AttackRange(range) => {
            let values = [
                range.min_reach,
                range.max_reach,
                range.min_creative_reach,
                range.max_creative_reach,
                range.hitbox_margin,
                range.mob_factor,
            ];
            output.extend(values.into_iter().flat_map(f32::to_be_bytes));
        }
        Builtin::PiercingWeapon(weapon) => writer.piercing_weapon(weapon, output)?,
        Builtin::AttackAnimation(AttackAnimation(swing))
        | Builtin::InteractAnimation(InteractAnimation(swing)) => {
            writer.swing_animation(swing, output)?;
        }
        Builtin::MapDecorations(_) => writer.saved_form_as_nbt(value, output)?,
        Builtin::Profile(profile) => profile
            .encode(&mut *output)
            .map_err(|_| WireError::BadValue(writer.component))?,
        Builtin::CustomName(CustomName(text)) | Builtin::ItemName(ItemName(text)) => {
            write_text(text, writer.component, output)?;
        }
        Builtin::Lore(lore) => {
            if lore.lines.len() > Lore::MAX_LINES {
                return Err(WireError::OutOfRange(writer.component));
            }
            put_length(output, lore.lines.len())?;
            for line in lore.lines.iter() {
                write_text(line, writer.component, output)?;
            }
        }
        Builtin::DyedColor(DyedColor(color)) => output.extend_from_slice(&color.0.to_be_bytes()),
        Builtin::CustomModelData(data) => writer.custom_model_data(data, output)?,
        Builtin::EnchantmentGlintOverride(EnchantmentGlintOverride(value)) => {
            put_boolean(output, *value);
        }
        Builtin::BlockState(state) => {
            writer.list(state.properties(), output, |writer, property, output| {
                writer.string(&property.name, output)?;
                writer.string(&property.value, output)
            })?;
        }
        Builtin::LodestoneTracker(tracker) => {
            writer.optional(tracker.target.as_ref(), output, |writer, target, output| {
                writer.identifier(target.dimension(), output)?;
                target
                    .pos
                    .encode(&mut *output)
                    .map_err(|_| WireError::OutOfRange(writer.component))
            })?;
            put_boolean(output, tracker.tracked);
        }
        Builtin::Trim(trim) => writer.trim(trim, output)?,
        Builtin::PotionContents(contents) => writer.potion_contents(contents, output)?,
        Builtin::CustomData(CustomData(compound)) => compound
            .encode(&mut *output)
            .map_err(|_| WireError::BadValue(writer.component))?,
        Builtin::SuspiciousStewEffects(SuspiciousStewEffects(effects)) => {
            writer.list(effects, output, |_, effect, output| {
                put_var_int(output, i32::from(effect.effect.0));
                put_var_int(output, effect.duration);
                Ok(())
            })?;
        }
        Builtin::OminousBottleAmplifier(OminousBottleAmplifier(amplifier)) => {
            put_var_int(output, *amplifier);
        }
        Builtin::PaintingVariant(variant) => write_registry_reference(output, variant.0.0),
        Builtin::Instrument(Instrument(instrument)) => writer.instrument(instrument, output)?,
        Builtin::ChargedProjectiles(value) => writer.charged_projectiles(value, output)?,
        Builtin::BundleContents(value) => writer.list(&value.0, output, Writer::list_template)?,
        Builtin::FireworkExplosion(explosion) => writer.firework_explosion(explosion, output)?,
        Builtin::Fireworks(fireworks) => writer.fireworks(fireworks, output)?,
        Builtin::BannerPatterns(value) => writer.list(&value.0, output, Writer::banner_layer)?,
        Builtin::Container(container) => writer.container(container, output)?,
        Builtin::Bees(value) => writer.list(&value.0, output, Writer::bee)?,
        Builtin::ContainerLoot(_) => writer.saved_form_as_nbt(value, output)?,
    }
    Ok(())
}

fn put_boolean(output: &mut Vec<u8>, value: bool) {
    output.push(u8::from(value));
}

struct Writer<'names, L> {
    component: BuiltinKey,
    names: &'names L,
    depth: u32,
}

impl<L: NameLookup> Writer<'_, L> {
    fn identifier(
        &self,
        location: ResourceLocation<'_>,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        location
            .encode(&mut *output)
            .map_err(|_| WireError::OutOfRange(self.component))
    }

    fn saved_form_as_nbt(&self, value: &Builtin, output: &mut Vec<u8>) -> Result<(), WireError> {
        let tag = saved_form(value, self.names, &mut TagSink).map_err(Fault::into_wire)?;
        tag.encode(&mut *output)
            .map_err(|_| WireError::BadValue(self.component))
    }

    fn list_id<T: PartialEq>(
        &self,
        list: &[T],
        value: T,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        let index = list
            .iter()
            .position(|entry| *entry == value)
            .ok_or(WireError::BadValue(self.component))?;
        put_length(output, index)
    }

    fn attribute_modifiers(
        &self,
        modifiers: &AttributeModifiers,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        put_length(output, modifiers.modifiers.len())?;
        for modifier in modifiers.modifiers.iter() {
            put_var_int(output, i32::from(modifier.attribute.0));
            self.identifier(modifier.id(), output)?;
            output.extend_from_slice(&modifier.amount.to_be_bytes());
            put_var_int(output, i32::from(u8::from(modifier.operation)));
            self.list_id(&SlotGroup::ALL, modifier.slot, output)?;
            match &modifier.display {
                ModifierDisplay::Default => put_var_int(output, WIRE_DISPLAY_DEFAULT),
                ModifierDisplay::Hidden => put_var_int(output, WIRE_DISPLAY_HIDDEN),
                ModifierDisplay::Override(text) => {
                    put_var_int(output, WIRE_DISPLAY_OVERRIDE);
                    write_text(text, self.component, output)?;
                }
            }
        }
        Ok(())
    }

    fn tool(&self, tool: &Tool, output: &mut Vec<u8>) -> Result<(), WireError> {
        put_length(output, tool.rules.len())?;
        for rule in tool.rules.iter() {
            self.block_set(&rule.blocks, output)?;
            put_boolean(output, rule.speed().is_some());
            if let Some(speed) = rule.speed() {
                output.extend_from_slice(&speed.to_be_bytes());
            }
            put_boolean(output, rule.correct_for_drops.is_some());
            if let Some(correct_for_drops) = rule.correct_for_drops {
                put_boolean(output, correct_for_drops);
            }
        }
        output.extend_from_slice(&tool.default_mining_speed.to_be_bytes());
        put_var_int(output, tool.damage_per_block);
        put_boolean(output, tool.can_destroy_blocks_in_creative);
        Ok(())
    }

    fn block_set(&self, blocks: &BlockSet, output: &mut Vec<u8>) -> Result<(), WireError> {
        match blocks {
            BlockSet::Tag(block_tag) => {
                let name = self
                    .names
                    .tag_name(NameTable::Block, block_tag.0)
                    .ok_or(WireError::UnnamedId(NameTable::Block))?;
                put_var_int(output, WIRE_HOLDER_SET_TAG);
                self.identifier(name, output)
            }
            BlockSet::Blocks(blocks) => {
                let form = blocks.len().checked_add(1).ok_or(WireError::TooLong)?;
                put_length(output, form)?;
                for block in blocks.iter() {
                    put_var_int(output, i32::from(block.0));
                }
                Ok(())
            }
        }
    }

    fn equippable(&self, equippable: &Equippable, output: &mut Vec<u8>) -> Result<(), WireError> {
        self.list_id(&EquippableSlot::ALL, equippable.slot, output)?;
        self.optional(equippable.equip_sound.as_ref(), output, Self::sound_event)?;
        let asset_id = equippable.asset_id.as_ref().map(Identifier::as_location);
        self.optional(asset_id, output, Self::identifier)?;
        let camera_overlay = equippable
            .camera_overlay
            .as_ref()
            .map(Identifier::as_location);
        self.optional(camera_overlay, output, Self::identifier)?;
        self.optional(
            equippable.allowed_entities.as_ref(),
            output,
            Self::entity_type_set,
        )?;
        put_boolean(output, equippable.dispensable);
        put_boolean(output, equippable.swappable);
        put_boolean(output, equippable.damage_on_hurt);
        put_boolean(output, equippable.equip_on_interact);
        put_boolean(output, equippable.can_be_sheared);
        self.optional(
            equippable.shearing_sound.as_ref(),
            output,
            Self::sound_event,
        )
    }

    fn optional<T>(
        &self,
        value: Option<T>,
        output: &mut Vec<u8>,
        write: impl FnOnce(&Self, T, &mut Vec<u8>) -> Result<(), WireError>,
    ) -> Result<(), WireError> {
        put_boolean(output, value.is_some());
        value.map_or(Ok(()), |value| write(self, value, output))
    }

    fn sound_event(&self, sound: &SoundEventRef, output: &mut Vec<u8>) -> Result<(), WireError> {
        match sound {
            SoundEventRef::Reference(id) => {
                write_registry_reference(output, id.0);
                Ok(())
            }
            SoundEventRef::Inline(inline) => {
                put_var_int(output, WIRE_INLINE_VALUE);
                self.identifier(inline.sound_id.as_location(), output)?;
                self.optional(inline.range.0, output, |_, range, output| {
                    output.extend_from_slice(&range.to_be_bytes());
                    Ok(())
                })
            }
        }
    }

    fn string(&self, value: &str, output: &mut Vec<u8>) -> Result<(), WireError> {
        value
            .encode(&mut *output)
            .map_err(|_| WireError::OutOfRange(self.component))
    }

    fn list<T>(
        &self,
        values: &[T],
        output: &mut Vec<u8>,
        mut write: impl FnMut(&Self, &T, &mut Vec<u8>) -> Result<(), WireError>,
    ) -> Result<(), WireError> {
        put_length(output, values.len())?;
        for value in values {
            write(self, value, output)?;
        }
        Ok(())
    }

    fn custom_model_data(
        &self,
        data: &CustomModelData,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        self.list(&data.floats, output, |_, value, output| {
            output.extend_from_slice(&value.to_be_bytes());
            Ok(())
        })?;
        self.list(&data.flags, output, |_, value, output| {
            put_boolean(output, *value);
            Ok(())
        })?;
        self.list(&data.strings, output, |writer, value, output| {
            writer.string(value, output)
        })?;
        self.list(&data.colors, output, |_, color, output| {
            output.extend_from_slice(&color.0.to_be_bytes());
            Ok(())
        })
    }

    fn trim(&self, trim: &Trim, output: &mut Vec<u8>) -> Result<(), WireError> {
        match &trim.material {
            RegistryValue::Reference(id) => write_registry_reference(output, id.0),
            RegistryValue::Inline(material) => {
                put_var_int(output, WIRE_INLINE_VALUE);
                self.identifier(material.palette_id.as_location(), output)?;
                write_text(&material.description, self.component, output)?;
            }
        }
        match &trim.pattern {
            RegistryValue::Reference(id) => write_registry_reference(output, id.0),
            RegistryValue::Inline(pattern) => {
                put_var_int(output, WIRE_INLINE_VALUE);
                self.identifier(pattern.asset_id.as_location(), output)?;
                write_text(&pattern.description, self.component, output)?;
                put_boolean(output, pattern.decal);
            }
        }
        Ok(())
    }

    fn potion_contents(
        &self,
        contents: &PotionContents,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        self.optional(contents.potion, output, |_, potion, output| {
            put_var_int(output, i32::from(potion.0));
            Ok(())
        })?;
        self.optional(contents.custom_color, output, |_, color, output| {
            output.extend_from_slice(&color.to_be_bytes());
            Ok(())
        })?;
        self.list(&contents.custom_effects, output, |_, effect, output| {
            put_var_int(output, i32::from(effect.effect.0));
            put_var_int(output, i32::from(effect.amplifier));
            put_var_int(output, effect.duration);
            put_boolean(output, effect.ambient);
            put_boolean(output, effect.show_particles);
            put_boolean(output, effect.show_icon);
            put_boolean(output, false);
            Ok(())
        })?;
        self.optional(contents.custom_name.as_deref(), output, Self::string)
    }

    fn instrument(
        &self,
        instrument: &RegistryValue<InstrumentId, InlineInstrument>,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        match instrument {
            RegistryValue::Reference(id) => {
                write_registry_reference(output, id.0);
                Ok(())
            }
            RegistryValue::Inline(inline) => {
                put_var_int(output, WIRE_INLINE_VALUE);
                self.sound_event(&inline.sound_event, output)?;
                output.extend_from_slice(&inline.use_duration.to_be_bytes());
                output.extend_from_slice(&inline.range.to_be_bytes());
                put_var_int(output, inline.durability_damage);
                write_text(&inline.description, self.component, output)
            }
        }
    }

    fn list_template(&self, stack: &ItemTemplate, output: &mut Vec<u8>) -> Result<(), WireError> {
        self.template(stack, output, LIST_TEMPLATE_LEVELS)
    }

    fn template(
        &self,
        stack: &ItemTemplate,
        output: &mut Vec<u8>,
        levels: u32,
    ) -> Result<(), WireError> {
        let depth = self.depth.saturating_add(levels);
        if depth > MAX_DEPTH {
            return Err(WireError::TooDeep);
        }
        let item = self
            .names
            .name(NameTable::Item, stack.kind.0)
            .ok_or(WireError::UnnamedId(NameTable::Item))?;
        if is_air(item) {
            return Err(WireError::EmptyStack);
        }
        put_var_int(output, i32::from(stack.kind.0));
        put_var_int(output, i32::from(stack.count.get()));
        write_patch(stack.patch(), self.names, Entries::Bare, depth, output)
    }

    fn charged_projectiles(
        &self,
        ChargedProjectiles(projectiles): &ChargedProjectiles,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        self.limited_list(
            projectiles,
            ChargedProjectiles::MAX_PROJECTILES,
            output,
            Self::list_template,
        )
    }

    fn container(&self, container: &Container, output: &mut Vec<u8>) -> Result<(), WireError> {
        self.list(container.slots(), output, |writer, slot, output| {
            writer.optional(slot.as_ref(), output, |writer, stack, output| {
                writer.template(stack, output, SLOT_TEMPLATE_LEVELS)
            })
        })
    }

    fn limited_list<T>(
        &self,
        values: &[T],
        max: usize,
        output: &mut Vec<u8>,
        write: impl FnMut(&Self, &T, &mut Vec<u8>) -> Result<(), WireError>,
    ) -> Result<(), WireError> {
        if values.len() > max {
            return Err(WireError::OutOfRange(self.component));
        }
        self.list(values, output, write)
    }

    fn fireworks(&self, fireworks: &Fireworks, output: &mut Vec<u8>) -> Result<(), WireError> {
        put_var_int(output, i32::from(fireworks.flight_duration));
        self.limited_list(
            &fireworks.explosions,
            Fireworks::MAX_EXPLOSIONS,
            output,
            Self::firework_explosion,
        )
    }

    fn bee(&self, occupant: &BeeOccupant, output: &mut Vec<u8>) -> Result<(), WireError> {
        put_var_int(output, i32::from(occupant.entity_data.entity_type.0));
        occupant
            .entity_data
            .data()
            .encode(&mut *output)
            .map_err(|_| WireError::BadValue(self.component))?;
        put_var_int(output, occupant.ticks_in_hive);
        put_var_int(output, occupant.min_ticks_in_hive);
        Ok(())
    }

    fn firework_explosion(
        &self,
        explosion: &FireworkExplosion,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        self.list_id(&FireworkShape::ALL, explosion.shape, output)?;
        for colors in [&explosion.colors, &explosion.fade_colors] {
            self.list(colors, output, |_, color, output| {
                output.extend_from_slice(&color.to_be_bytes());
                Ok(())
            })?;
        }
        put_boolean(output, explosion.has_trail);
        put_boolean(output, explosion.has_twinkle);
        Ok(())
    }

    fn banner_layer(&self, layer: &BannerLayer, output: &mut Vec<u8>) -> Result<(), WireError> {
        match &layer.pattern {
            RegistryValue::Reference(id) => write_registry_reference(output, id.0),
            RegistryValue::Inline(pattern) => {
                put_var_int(output, WIRE_INLINE_VALUE);
                self.identifier(pattern.asset_id.as_location(), output)?;
                self.string(&pattern.translation_key, output)?;
            }
        }
        self.list_id(&DyeColor::ALL, layer.color, output)
    }

    fn entity_type_set(
        &self,
        entity_types: &EntityTypeSet,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        match entity_types {
            EntityTypeSet::Tag(entity_tag) => {
                let name = self
                    .names
                    .tag_name(NameTable::EntityType, entity_tag.0)
                    .ok_or(WireError::UnnamedId(NameTable::EntityType))?;
                put_var_int(output, WIRE_HOLDER_SET_TAG);
                self.identifier(name, output)
            }
            EntityTypeSet::EntityTypes(entity_types) => {
                let form = entity_types
                    .len()
                    .checked_add(1)
                    .ok_or(WireError::TooLong)?;
                put_length(output, form)?;
                for entity_type in entity_types.iter() {
                    put_var_int(output, i32::from(entity_type.0));
                }
                Ok(())
            }
        }
    }

    fn piercing_weapon(
        &self,
        weapon: &PiercingWeapon,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        put_boolean(output, weapon.deals_knockback);
        put_boolean(output, weapon.dismounts);
        self.optional(weapon.sound.as_ref(), output, Self::sound_event)?;
        self.optional(weapon.hit_sound.as_ref(), output, Self::sound_event)
    }

    fn swing_animation(
        &self,
        swing: &SwingAnimation,
        output: &mut Vec<u8>,
    ) -> Result<(), WireError> {
        self.list_id(&SwingKind::ALL, swing.kind, output)?;
        put_var_int(output, swing.duration);
        Ok(())
    }
}

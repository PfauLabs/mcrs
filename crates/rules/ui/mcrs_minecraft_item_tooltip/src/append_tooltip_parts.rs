use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::StackView;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_profile::ProfileIdentity;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::Color;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_text::Text;
use serde::Deserialize;

use crate::ItemAvailability;
use crate::TooltipDetail;
use crate::TooltipInputs;
use crate::TooltipView;
use crate::advanced_parts::advanced_parts;
use crate::attribute_parts::attribute_parts;
use crate::enchantment_parts::enchantment_parts;
use crate::listed_enchantments::ListedEnchantments;
use crate::map_parts::map_parts;
use crate::tooltip_display::TooltipDisplay;
use crate::visible::Visible;

pub fn append_tooltip_parts<N: NameLookup>(
    stack: &ItemStack,
    items: &ItemTable,
    names: &N,
    inputs: &TooltipInputs<'_>,
    parts: &mut Vec<Text>,
) {
    let view = StackWithTable::new(stack, items);
    let display: Option<TooltipDisplay<'_>> = mcrs_minecraft_item_shape::Holds::get(&view);
    let hidden = display.is_some_and(|display| display.hide_tooltip);
    if hidden && inputs.view != TooltipView::Creative {
        return;
    }
    let visible = Visible {
        view,
        names,
        display,
    };
    parts.push(name_part(stack, items));
    if inputs.view == TooltipView::Creative {
        parts.extend(random_painting_part(&visible));
    }
    if let Some(map_id) = visible.component::<MapId>() {
        map_parts(&visible, *map_id, inputs, parts);
    }
    if let Some(enchantments) = visible.held::<ListedEnchantments>() {
        enchantment_parts(&enchantments.levels(), inputs, parts);
    }
    if let Some(profile) = visible.component::<Profile>() {
        parts.extend(profile_part(profile));
    }
    if visible.shows(LORE) {
        parts.extend(lore_lines(&visible.view).map(|line| {
            Text::default()
                .color(Color::DARK_PURPLE)
                .italic()
                .add_child(line)
        }));
    }
    if let Some(modifiers) = visible.held::<AttributeModifiers<'_>>() {
        attribute_parts(modifiers, inputs.attack, parts);
    }
    let unbreakable: Option<Unbreakable> = visible.held();
    if unbreakable.is_some() {
        parts.push(Text::translate("item.unbreakable", Vec::new()).color(Color::BLUE));
    }
    if inputs.detail == TooltipDetail::Advanced {
        advanced_parts(&visible, parts);
    }
    if inputs.availability == ItemAvailability::Disabled {
        parts.push(Text::translate("item.disabled", Vec::new()).color(Color::RED));
    }
}

const CUSTOM_NAME: ComponentType = ComponentType(DataComponentType::CustomName.id().number());
const ITEM_NAME: ComponentType = ComponentType(DataComponentType::ItemName.id().number());
const LORE: ComponentType = ComponentType(DataComponentType::Lore.id().number());
const RARITY: ComponentType = ComponentType(DataComponentType::Rarity.id().number());

fn text_of(value: ValueRef<'_>) -> Option<Text> {
    match ValueView::of(value) {
        Ok(ValueView::Leaf(Leaf::Text(tape))) => Text::deserialize(tape).ok(),
        _ => None,
    }
}

fn lore_lines<'a>(view: &'a StackWithTable<'_, ItemTable>) -> impl Iterator<Item = Text> + 'a {
    let elements = match view.value(LORE).map(ValueView::of) {
        Some(Ok(ValueView::Elements(elements))) => Some(elements),
        _ => None,
    };
    elements
        .into_iter()
        .flatten()
        .map_while(Result::ok)
        .filter_map(text_of)
}

#[must_use]
pub fn item_name(stack: &ItemStack, items: &ItemTable) -> Option<Text> {
    let view = StackWithTable::new(stack, items);
    if let Some(name) = view.value(CUSTOM_NAME).and_then(text_of) {
        return Some(name);
    }
    head_name(view).or_else(|| view.value(ITEM_NAME).and_then(text_of))
}

fn head_name(view: StackWithTable<'_, ItemTable>) -> Option<Text> {
    let item = view.table().name(NameTable::Item, view.kind().0)?;
    if item.namespace() != "minecraft" || item.path() != "player_head" {
        return None;
    }
    let player = match &view.get::<Profile>()?.profile {
        ProfileIdentity::Full(profile) => &profile.name,
        ProfileIdentity::Partial { name, .. } => name.as_ref()?,
    };
    Some(Text::translate(
        "block.minecraft.player_head.named",
        vec![Text::text(player.0.clone())],
    ))
}

pub(crate) fn name_part(stack: &ItemStack, items: &ItemTable) -> Text {
    let view = StackWithTable::new(stack, items);
    let part = Text::default()
        .color(rarity_color(view))
        .add_child(item_name(stack, items).unwrap_or_default());
    match view.value(CUSTOM_NAME) {
        Some(_) => part.italic(),
        None => part,
    }
}

fn rarity_color(view: StackWithTable<'_, ItemTable>) -> Color {
    let rarity = match view.value(RARITY).map(ValueView::of) {
        Some(Ok(ValueView::Leaf(Leaf::Word(word)))) => word.id,
        _ => 0,
    };
    let held: Option<ListedEnchantments<'_>> = mcrs_minecraft_item_shape::Holds::get(&view);
    let enchanted = held.is_some_and(|enchantments| !enchantments.is_empty());
    match (rarity, enchanted) {
        (0, false) => Color::WHITE,
        (1, false) => Color::YELLOW,
        (2, false) | (0 | 1, true) => Color::AQUA,
        _ => Color::LIGHT_PURPLE,
    }
}

pub(crate) fn profile_part(profile: &Profile) -> Option<Text> {
    let ProfileIdentity::Partial {
        name,
        id,
        properties,
    } = &profile.profile
    else {
        return None;
    };
    let dynamic = properties.is_empty() && name.is_some() != id.is_some();
    dynamic.then(|| Text::translate("component.profile.dynamic", Vec::new()).color(Color::GRAY))
}

const PAINTING: ResourceLocation<'static> = rl!("minecraft:painting");

pub(crate) fn random_painting_part<N: NameLookup>(visible: &Visible<'_, N>) -> Option<Text> {
    let painting = visible.view.table().id(NameTable::Item, PAINTING)?;
    let random = visible.view.kind().0 == painting
        && !visible.holds(DataComponentType::PaintingVariant)
        && visible.shows(ComponentType(
            DataComponentType::PaintingVariant.id().number(),
        ));
    random.then(|| Text::translate("painting.random", Vec::new()).color(Color::GRAY))
}

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::Record;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::Color;
use mcrs_minecraft_text::Style;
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
use crate::tooltip_inputs::MapId;
use crate::visible::Visible;

pub fn append_tooltip_parts(
    stack: &ItemStack,
    items: &ItemTable,
    inputs: &TooltipInputs<'_>,
    parts: &mut Vec<Text>,
) {
    let view = StackWithTable::new(stack, items);
    let display: Option<TooltipDisplay<'_>> = mcrs_minecraft_item_shape::Holds::get(&view);
    let hidden = display.is_some_and(|display| display.hide_tooltip);
    if hidden && inputs.view != TooltipView::Creative {
        return;
    }
    let visible = Visible { view, display };
    parts.push(name_part(stack, items));
    if inputs.view == TooltipView::Creative {
        parts.extend(random_painting_part(&visible));
    }
    if let Some(map_id) = map_id(&visible) {
        map_parts(&visible, map_id, inputs, parts);
    }
    if let Some(enchantments) = visible.held::<ListedEnchantments>() {
        enchantment_parts(&enchantments.levels(), inputs, parts);
    }
    if visible.value(DataComponentType::Profile).is_some() {
        parts.extend(profile_part(&visible.view));
    }
    if visible.shows(LORE) {
        parts.extend(lore_lines(&visible.view).map(|line| {
            Text::default()
                .styled(Style::new().color(Color::DARK_PURPLE).italic())
                .child(line)
        }));
    }
    if let Some(modifiers) = visible.held::<AttributeModifiers<'_>>() {
        attribute_parts(modifiers, inputs.attack, parts);
    }
    let unbreakable: Option<Unbreakable> = visible.held();
    if unbreakable.is_some() {
        parts.push(
            Text::translate("item.unbreakable", Vec::new()).styled(Style::new().color(Color::BLUE)),
        );
    }
    if inputs.detail == TooltipDetail::Advanced {
        advanced_parts(&visible, parts);
    }
    if inputs.availability == ItemAvailability::Disabled {
        parts.push(
            Text::translate("item.disabled", Vec::new()).styled(Style::new().color(Color::RED)),
        );
    }
}

const CUSTOM_NAME: ComponentType = ComponentType(DataComponentType::CustomName.id().number());
const ITEM_NAME: ComponentType = ComponentType(DataComponentType::ItemName.id().number());
const LORE: ComponentType = ComponentType(DataComponentType::Lore.id().number());
const PROFILE: ComponentType = ComponentType(DataComponentType::Profile.id().number());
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
fn item_name(stack: &ItemStack, items: &ItemTable) -> Option<Text> {
    let view = StackWithTable::new(stack, items);
    if let Some(name) = view.value(CUSTOM_NAME).and_then(text_of) {
        return Some(name);
    }
    head_name(view).or_else(|| default_name(stack, items))
}

#[must_use]
pub fn default_name(stack: &ItemStack, items: &ItemTable) -> Option<Text> {
    StackWithTable::new(stack, items)
        .value(ITEM_NAME)
        .and_then(text_of)
}

fn head_name(view: StackWithTable<'_, ItemTable>) -> Option<Text> {
    let item = view.table().name(view.kind().0)?;
    if item.namespace() != "minecraft" || item.path() != "player_head" {
        return None;
    }
    let (index, record) = profile_record(&view)?;
    let player = optional_string(record.field(name_field(index)).ok()?)?;
    Some(Text::translate(
        "block.minecraft.player_head.named",
        vec![Text::plain(String::from(player))],
    ))
}

pub(crate) fn name_part(stack: &ItemStack, items: &ItemTable) -> Text {
    let view = StackWithTable::new(stack, items);
    let part = Text::default()
        .styled(Style::new().color(rarity_color(view)))
        .child(item_name(stack, items).unwrap_or_default());
    match view.value(CUSTOM_NAME) {
        Some(_) => part.styled(Style::new().italic()),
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

fn map_id(visible: &Visible<'_>) -> Option<MapId> {
    match ValueView::of(visible.value(DataComponentType::MapId)?) {
        Ok(ValueView::Leaf(Leaf::Int(id))) => Some(MapId(id)),
        _ => None,
    }
}

fn profile_record<'a>(view: &'a StackWithTable<'_, ItemTable>) -> Option<(u32, Record<'a>)> {
    let ValueView::Case { index, value } = ValueView::of(view.value(PROFILE)?).ok()? else {
        return None;
    };
    match ValueView::of(value).ok()? {
        ValueView::Record(record) => Some((index, record)),
        _ => None,
    }
}

const fn name_field(case: u32) -> u8 {
    if case == 0 { 0 } else { 1 }
}

fn optional_string(value: ValueRef<'_>) -> Option<&str> {
    let value = match ValueView::of(value).ok()? {
        ValueView::Optional(inner) => inner?,
        _ => value,
    };
    match ValueView::of(value).ok()? {
        ValueView::Leaf(Leaf::String(text)) => Some(text),
        _ => None,
    }
}

fn is_present(value: ValueRef<'_>) -> bool {
    matches!(ValueView::of(value), Ok(ValueView::Optional(Some(_))))
}

fn profile_part(view: &StackWithTable<'_, ItemTable>) -> Option<Text> {
    let (index, record) = profile_record(view)?;
    if index != 0 {
        return None;
    }
    let name = is_present(record.field(0).ok()?);
    let id = is_present(record.field(1).ok()?);
    let no_properties = matches!(
        ValueView::of(record.field(2).ok()?),
        Ok(ValueView::Elements(elements)) if elements.len() == 0
    );
    (no_properties && name != id).then(|| {
        Text::translate("component.profile.dynamic", Vec::new())
            .styled(Style::new().color(Color::GRAY))
    })
}

const PAINTING: ResourceLocation<'static> = rl!("minecraft:painting");

pub(crate) fn random_painting_part(visible: &Visible<'_>) -> Option<Text> {
    let painting = visible.view.table().id(PAINTING)?;
    let random = visible.view.kind().0 == painting
        && !visible.holds(DataComponentType::PaintingVariant)
        && visible.shows(ComponentType(
            DataComponentType::PaintingVariant.id().number(),
        ));
    random.then(|| {
        Text::translate("painting.random", Vec::new()).styled(Style::new().color(Color::GRAY))
    })
}

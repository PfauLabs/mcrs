use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_item_component::AttributeModifiers;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::CustomName;
use mcrs_minecraft_item_component::ItemName;
use mcrs_minecraft_item_component::Lore;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::Neutral;
use mcrs_minecraft_item_component::PaintingVariant;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_item_component::Rarity;
use mcrs_minecraft_item_component::TooltipDisplay;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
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

use crate::ItemAvailability;
use crate::TooltipDetail;
use crate::TooltipInputs;
use crate::TooltipView;
use crate::advanced_parts::advanced_parts;
use crate::attribute_parts::attribute_parts;
use crate::enchantment_parts::enchantment_parts;
use crate::listed_enchantments::ListedEnchantments;
use crate::map_parts::map_parts;
use crate::visible::Visible;

pub fn append_tooltip_parts<N: NameLookup>(
    stack: &ItemStack,
    items: &ItemTable,
    names: &N,
    inputs: &TooltipInputs<'_>,
    parts: &mut Vec<Text>,
) {
    let view = StackWithTable::new(stack, items);
    let display = view
        .get::<TooltipDisplay>()
        .unwrap_or(<TooltipDisplay as Neutral>::NEUTRAL);
    if display.hide_tooltip && inputs.view != TooltipView::Creative {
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
    if let Some(lore) = visible.component::<Lore>() {
        let lines = lore.lines.iter().map(|line| {
            Text::default()
                .color(Color::DARK_PURPLE)
                .italic()
                .add_child(line.clone())
        });
        parts.extend(lines);
    }
    if let Some(modifiers) = visible.component::<AttributeModifiers>() {
        attribute_parts(&modifiers.modifiers, inputs.attack, parts);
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

#[must_use]
pub fn item_name(stack: &ItemStack, items: &ItemTable) -> Option<Text> {
    let view = StackWithTable::new(stack, items);
    if let Some(CustomName(name)) = view.get::<CustomName>() {
        return Some(name.clone());
    }
    head_name(view).or_else(|| view.get::<ItemName>().map(|ItemName(name)| name.clone()))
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
    match view.get::<CustomName>() {
        Some(_) => part.italic(),
        None => part,
    }
}

fn rarity_color(view: StackWithTable<'_, ItemTable>) -> Color {
    let rarity = view.get::<Rarity>().copied().unwrap_or(Rarity::Common);
    let held: Option<ListedEnchantments<'_>> = mcrs_minecraft_item_shape::Holds::get(&view);
    let enchanted = held.is_some_and(|enchantments| !enchantments.is_empty());
    match (rarity, enchanted) {
        (Rarity::Common, false) => Color::WHITE,
        (Rarity::Uncommon, false) => Color::YELLOW,
        (Rarity::Rare, false) | (Rarity::Common | Rarity::Uncommon, true) => Color::AQUA,
        (Rarity::Epic, _) | (Rarity::Rare, true) => Color::LIGHT_PURPLE,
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
        && visible.view.get::<PaintingVariant>().is_none()
        && visible.shown(BuiltinKey::PaintingVariant);
    random.then(|| Text::translate("painting.random", Vec::new()).color(Color::GRAY))
}

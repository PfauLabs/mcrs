use alloc::format;
use alloc::vec::Vec;
use core::num::NonZeroU8;

use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::Color;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_text::Text;

use crate::EnchantmentClass;
use crate::TooltipInputs;

pub(crate) fn enchantment_parts(
    levels: &[(Id<Enchantment>, NonZeroU8)],
    inputs: &TooltipInputs<'_>,
    parts: &mut Vec<Text>,
) {
    for enchantment in inputs.tooltip_order {
        let ordered = levels.iter().find(|level| level.0 == *enchantment);
        parts.extend(ordered.and_then(|level| enchantment_part(*level, inputs)));
    }
    let others = levels
        .iter()
        .filter(|level| !inputs.tooltip_order.contains(&level.0));
    parts.extend(others.filter_map(|level| enchantment_part(*level, inputs)));
}

fn enchantment_part(
    level: (Id<Enchantment>, NonZeroU8),
    inputs: &TooltipInputs<'_>,
) -> Option<Text> {
    let entry = inputs.enchantments.get(level.0.index())?;
    let mut part = entry.description.clone().default_color(match entry.class {
        EnchantmentClass::Curse => Color::RED,
        EnchantmentClass::Other => Color::GRAY,
    });
    if level.1.get() != 1 || entry.max_level != 1 {
        part.extra.push(Text::text(" "));
        part.extra.push(Text::translate(
            format!("enchantment.level.{}", level.1),
            Vec::new(),
        ));
    }
    Some(part)
}

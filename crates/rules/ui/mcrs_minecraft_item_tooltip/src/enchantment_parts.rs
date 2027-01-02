use alloc::format;
use alloc::vec::Vec;
use core::num::NonZeroU8;

use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::Text;

use crate::TooltipInputs;

pub(crate) fn enchantment_parts(
    levels: &[(Id<Enchantment>, NonZeroU8)],
    inputs: &TooltipInputs<'_>,
    parts: &mut Vec<Text>,
) {
    let tooltips = inputs.enchantments;
    for enchantment in tooltips.tooltip_order() {
        let ordered = levels.iter().find(|level| level.0 == *enchantment);
        parts.extend(ordered.and_then(|level| enchantment_part(*level, inputs)));
    }
    let others = levels
        .iter()
        .filter(|level| !tooltips.tooltip_order().contains(&level.0));
    parts.extend(others.filter_map(|level| enchantment_part(*level, inputs)));
}

fn enchantment_part(
    level: (Id<Enchantment>, NonZeroU8),
    inputs: &TooltipInputs<'_>,
) -> Option<Text> {
    let entry = inputs.enchantments.entry(level.0)?;
    let mut part = entry.description.clone();
    if level.1.get() != 1 || entry.max_level != 1 {
        part.extra.push(Text::plain(" "));
        part.extra.push(Text::translate(
            format!("enchantment.level.{}", level.1),
            Vec::new(),
        ));
    }
    Some(part)
}

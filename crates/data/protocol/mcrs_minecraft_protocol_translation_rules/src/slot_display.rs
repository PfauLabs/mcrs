use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::NetworkTag;
use mcrs_minecraft_protocol_translation_core::BudgetKind;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::id_set;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

use crate::stack::StackRules;
use crate::stack::Stacks;
use crate::stack::TagForm;
use crate::stack::TrimPattern;

#[must_use]
pub fn source_slot_display(remaps: &Remaps, id: i32) -> Option<SlotDisplayType> {
    let id = u32::try_from(id).ok()?;
    match remaps.from.slot_displays {
        Some(order) => order.key(id),
        None => u16::try_from(id)
            .ok()
            .and_then(SlotDisplayType::from_protocol_id),
    }
}

pub fn target_slot_display(
    remaps: &Remaps,
    kind: SlotDisplayType,
) -> Result<VarInt, TranslateError> {
    let id = match remaps.to.slot_displays {
        Some(order) => order.id(kind),
        None => Some(u32::from(kind.id().number())),
    };
    id.and_then(|id| i32::try_from(id).ok())
        .map(VarInt)
        .ok_or(TranslateError::Internal)
}

pub fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    display(rules, stacks, e, depth, None)
}

pub(crate) fn display<'a>(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'a, '_>,
    depth: u32,
    template: Option<&'a [u8]>,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let kind_field = e.read::<VarInt>()?;
    let kind = source_slot_display(stacks.remaps(), kind_field.value().0).ok_or(MALFORMED)?;
    if kind == SlotDisplayType::OnlyWithComponent {
        display(rules, stacks, e, depth, template)?;
        let component = e.read::<VarInt>()?;
        let source = u32::try_from(component.value().0).map_err(|_| MALFORMED)?;
        let Some(mapped) = (rules.component)(stacks.remaps(), source) else {
            e.remove(&kind_field)?;
            e.remove(&component)?;
            stacks.count(1);
            return Ok(());
        };
        let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
        e.replace_var_int(&component, mapped)?;
        return Ok(());
    }
    if kind == SlotDisplayType::Tag {
        return match rules.tags {
            TagForm::Name => e.read::<&[u8]>().map(drop),
            TagForm::HolderSet => tag_display(stacks.remaps(), e, &kind_field),
            TagForm::KeptHolderSet => id_set(e, &stacks.remaps().item, rules.recipes.repeated),
        };
    }
    let nested = match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel | SlotDisplayType::Tag => 0,
        SlotDisplayType::WithAnyPotion | SlotDisplayType::OnlyWithComponent => 1,
        SlotDisplayType::Item => return e.map_var_int(&stacks.remaps().item).map(drop),
        SlotDisplayType::ItemStack => return rules.displayed_down(stacks, e),
        SlotDisplayType::Dyed | SlotDisplayType::SmithingTrim | SlotDisplayType::WithRemainder => 2,
        SlotDisplayType::Composite => e.read::<VarInt>()?.value().0,
    };
    for _ in 0..nested {
        display(rules, stacks, e, depth, template)?;
    }
    match kind {
        SlotDisplayType::SmithingTrim => match rules.recipes.trim_pattern {
            TrimPattern::Holder => trim_pattern_holder(e),
            TrimPattern::Template => trim_pattern_display(rules, stacks, e, depth, template),
        },
        _ => Ok(()),
    }
}

fn trim_pattern_display<'a>(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'a, '_>,
    depth: u32,
    template: Option<&'a [u8]>,
) -> Result<(), TranslateError> {
    let holder = e.span(trim_pattern_holder)?;
    let Some(template) = template else {
        stacks.count(1);
        let empty = target_slot_display(stacks.remaps(), SlotDisplayType::Empty)?;
        return e.replace(&holder, &empty);
    };
    let mut counted_with_the_template = 0;
    let mut copied = stacks.counting(&mut counted_with_the_template);
    e.replace_source(&holder, template, |source| {
        display(rules, &mut copied, source, depth, None)
    })
}

pub fn trim_pattern_holder(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    if e.read::<VarInt>()?.value().0 == 0 {
        e.read::<&[u8]>()?;
        e.read::<NetworkTag>()?;
        e.bytes(1)?;
    }
    Ok(())
}

fn tag_display<'a>(
    down: &Remaps,
    e: &mut Editor<'a, '_>,
    kind: &Part<'a, VarInt>,
) -> Result<(), TranslateError> {
    let listed_field = e.read::<VarInt>()?;
    let listed = listed_field.value().0;
    if listed == 0 {
        e.remove(&listed_field)?;
        return e.read::<&[u8]>().map(drop);
    }
    if listed < 0 {
        return Err(MALFORMED);
    }
    let items = listed.checked_sub(1).ok_or(MALFORMED)?;
    let composite = target_slot_display(down, SlotDisplayType::Composite)?;
    e.replace(kind, &composite)?;
    e.replace(&listed_field, &VarInt(items))?;
    let item = target_slot_display(down, SlotDisplayType::Item)?;
    for _ in 0..items {
        let here = e.here();
        e.insert(&here, &item)?;
        e.map_var_int(&down.item)?;
    }
    Ok(())
}

use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::BudgetKind;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

use crate::splice::Stacks;
use crate::stack_rules::StackRules;
use crate::stack_rules::TagForm;

const OLDER_EMPTY: i32 = 0;
const OLDER_ANY_FUEL: i32 = 1;
const OLDER_ITEM: i32 = 2;
const OLDER_ITEM_STACK: i32 = 3;
const OLDER_TAG: i32 = 4;
const OLDER_SMITHING_TRIM: i32 = 5;
const OLDER_WITH_REMAINDER: i32 = 6;
const OLDER_COMPOSITE: i32 = 7;

pub fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let kind_field = e.read::<VarInt>()?;
    let kind = u16::try_from(kind_field.value().0)
        .ok()
        .and_then(SlotDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    if kind == SlotDisplayType::OnlyWithComponent {
        slot_display(rules, stacks, e, depth)?;
        let component = e.read::<VarInt>()?;
        let source = u32::try_from(component.value().0).map_err(|_| MALFORMED)?;
        let Some(mapped) = (rules.component)(stacks.remaps(), source) else {
            e.remove(&kind_field)?;
            e.remove(&component)?;
            stacks.count(1);
            return Ok(());
        };
        let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
        if mapped != component.value().0 {
            e.replace(&component, &VarInt(mapped))?;
        }
        return Ok(());
    }
    if kind == SlotDisplayType::Tag {
        return match rules.tags {
            TagForm::Name => e.read::<&[u8]>().map(drop),
            TagForm::HolderSet => tag_display(stacks.remaps(), e, &kind_field),
            TagForm::KeptHolderSet => e.holder_set(&stacks.remaps().item),
        };
    }
    let nested = match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel | SlotDisplayType::Tag => 0,
        SlotDisplayType::WithAnyPotion | SlotDisplayType::OnlyWithComponent => 1,
        SlotDisplayType::Item => return e.map_var_int(&stacks.remaps().item).map(drop),
        SlotDisplayType::ItemStack => return (rules.template)(stacks, e),
        SlotDisplayType::Dyed | SlotDisplayType::SmithingTrim | SlotDisplayType::WithRemainder => 2,
        SlotDisplayType::Composite => e.read::<VarInt>()?.value().0,
    };
    for _ in 0..nested {
        slot_display(rules, stacks, e, depth)?;
    }
    match kind {
        SlotDisplayType::SmithingTrim => e.trim_pattern_holder(),
        _ => Ok(()),
    }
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
    let composite = i32::from(SlotDisplayType::Composite.id().number());
    e.replace(kind, &VarInt(composite))?;
    e.replace(&listed_field, &VarInt(items))?;
    let item = VarInt(i32::from(SlotDisplayType::Item.id().number()));
    for _ in 0..items {
        let here = e.here();
        e.insert(&here, &item)?;
        e.map_var_int(&down.item)?;
    }
    Ok(())
}

pub fn slot_display_774(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let kind = e.read::<VarInt>()?.value().0;
    match kind {
        OLDER_EMPTY | OLDER_ANY_FUEL => Ok(()),
        OLDER_ITEM => e.map_var_int(&stacks.remaps().item).map(drop),
        OLDER_ITEM_STACK => (rules.template)(stacks, e),
        OLDER_TAG => e.read::<&[u8]>().map(drop),
        OLDER_SMITHING_TRIM => {
            slot_display_774(rules, stacks, e, depth)?;
            slot_display_774(rules, stacks, e, depth)?;
            e.trim_pattern_holder()
        }
        OLDER_WITH_REMAINDER => {
            slot_display_774(rules, stacks, e, depth)?;
            slot_display_774(rules, stacks, e, depth)
        }
        OLDER_COMPOSITE => {
            let listed = e.read::<VarInt>()?.value().0;
            (0..listed).try_for_each(|_| slot_display_774(rules, stacks, e, depth))
        }
        _ => Err(MALFORMED),
    }
}

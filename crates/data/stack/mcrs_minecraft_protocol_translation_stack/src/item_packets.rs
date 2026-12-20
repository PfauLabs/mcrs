use alloc::vec::Vec;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::wire::MAX_NESTING;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Records;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_recipe_key::recipe_display_keys::RecipeDisplayType;

use crate::splice::Stacks;
use crate::stack_rules::AdvancementPosition;
use crate::stack_rules::StackRules;

const ADVANCEMENT_BACKGROUND: i32 = 1;
const ADVANCEMENT_POSITION: usize = 8;
const MERCHANT_OFFER_TAIL: usize = 25;
const MORE_EQUIPMENT: u8 = 0x80;
const SLOT_LEN: usize = 2;

type ItemWalk = fn(&StackRules, &mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

pub fn item_packet(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    scratch: &mut Vec<u8>,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let (source, target) = (&rules.items.source, &rules.items.target);
    if id == source.merchant_offers {
        out.edit(edits, target.merchant_offers, body, |e| {
            merchant_offers(rules, stacks, e, scratch)
        })?;
        return Ok(true);
    }
    let walks: [(i32, i32, ItemWalk); 9] = [
        (source.set_cursor_item, target.set_cursor_item, cursor_item),
        (
            source.set_player_inventory,
            target.set_player_inventory,
            player_inventory,
        ),
        (source.set_equipment, target.set_equipment, equipment),
        (
            source.container_set_content,
            target.container_set_content,
            container_content,
        ),
        (
            source.container_set_slot,
            target.container_set_slot,
            container_slot,
        ),
        (source.update_recipes, target.update_recipes, recipes),
        (
            source.recipe_book_add,
            target.recipe_book_add,
            recipe_book_add,
        ),
        (
            source.place_ghost_recipe,
            target.place_ghost_recipe,
            ghost_recipe,
        ),
        (
            source.update_advancements,
            target.update_advancements,
            advancements,
        ),
    ];
    let Some((_, packet, walk)) = walks.into_iter().find(|(from, ..)| *from == id) else {
        return Ok(false);
    };
    out.edit(edits, packet, body, |e| walk(rules, stacks, e))?;
    Ok(true)
}

pub fn creative_slot(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
    up: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    out.edit(edits, target, body, |e| {
        e.bytes(SLOT_LEN)?;
        up(stacks, e)?;
        if e.rest().is_empty() {
            Ok(())
        } else {
            Err(MALFORMED)
        }
    })
}

fn cursor_item(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    (rules.stack)(stacks, e)
}

fn player_inventory(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    (rules.stack)(stacks, e)
}

fn container_slot(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<VarInt>()?;
    e.bytes(SLOT_LEN)?;
    (rules.stack)(stacks, e)
}

fn ghost_recipe(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    recipe_display(rules, stacks, e)
}

pub fn advancements(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(1)?;
    let added = e.read::<VarInt>()?.value().0;
    for _ in 0..added {
        e.read::<&[u8]>()?;
        if *e.read::<u8>()?.value() != 0 {
            e.read::<&[u8]>()?;
        }
        let displayed = *e.read::<u8>()?.value() != 0;
        if displayed {
            let title = e.span(|e| e.read::<WireNbt>().map(drop))?;
            let title = (rules.text)(e, &title)?;
            let description = e.span(|e| e.read::<WireNbt>().map(drop))?;
            let description = (rules.text)(e, &description)?;
            stacks.count(title.saturating_add(description));
            (rules.template)(stacks, e)?;
            e.read::<VarInt>()?;
            if e.read::<i32>()?.value() & ADVANCEMENT_BACKGROUND != 0 {
                e.read::<&[u8]>()?;
            }
            if rules.advancement == AdvancementPosition::InDisplay {
                e.bytes(ADVANCEMENT_POSITION)?;
            }
        }
        match rules.advancement {
            AdvancementPosition::InDisplay => {
                requirements(e)?;
                e.bytes(1)?;
                continue;
            }
            AdvancementPosition::KeptAfterRequirements => {
                requirements(e)?;
                e.bytes(1)?;
                e.bytes(ADVANCEMENT_POSITION)?;
                continue;
            }
            AdvancementPosition::AfterRequirements => {}
        }
        let before = e.here();
        requirements(e)?;
        e.bytes(1)?;
        let position = e.bytes(ADVANCEMENT_POSITION)?;
        if displayed {
            e.insert(&before, &RawBytes(position.bytes()))?;
        }
        e.remove(&position)?;
    }
    Ok(())
}

fn requirements(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let requirements = e.read::<VarInt>()?.value().0;
    for _ in 0..requirements {
        let alternatives = e.read::<VarInt>()?.value().0;
        for _ in 0..alternatives {
            e.read::<&[u8]>()?;
        }
    }
    Ok(())
}

pub fn equipment(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    loop {
        let slot = *e.read::<u8>()?.value();
        (rules.stack)(stacks, e)?;
        if slot & MORE_EQUIPMENT == 0 {
            return Ok(());
        }
    }
}

pub fn container_content(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<VarInt>()?;
    let slots = e.read::<VarInt>()?.value().0;
    for _ in 0..slots {
        (rules.stack)(stacks, e)?;
    }
    (rules.stack)(stacks, e)
}

pub fn merchant_offers(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    let offers = e.read::<VarInt>()?.value().0;
    for _ in 0..offers {
        cost(rules, stacks, e, scratch)?;
        (rules.stack)(stacks, e)?;
        if *e.read::<u8>()?.value() != 0 {
            cost(rules, stacks, e, scratch)?;
        }
        e.bytes(MERCHANT_OFFER_TAIL)?;
    }
    Ok(())
}

fn cost(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    e.map_var_int(&stacks.remaps().item)?;
    e.read::<VarInt>()?;
    (rules.required)(stacks, e, scratch)
}

pub fn recipes(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let sets = e.read::<VarInt>()?.value().0;
    for _ in 0..sets {
        e.read::<&[u8]>()?;
        let items = e.read::<VarInt>()?.value().0;
        for _ in 0..items {
            e.map_var_int(&stacks.remaps().item)?;
        }
    }
    let recipes = e.read::<VarInt>()?.value().0;
    for _ in 0..recipes {
        e.holder_set(&stacks.remaps().item)?;
        (rules.slot_display)(rules, stacks, e, MAX_NESTING)?;
    }
    Ok(())
}

pub fn recipe_book_add(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let entries = e.read::<VarInt>()?.value().0;
    for _ in 0..entries {
        e.read::<VarInt>()?;
        recipe_display(rules, stacks, e)?;
        e.read::<VarInt>()?;
        e.read::<VarInt>()?;
        if *e.read::<u8>()?.value() != 0 {
            let ingredients = e.read::<VarInt>()?.value().0;
            for _ in 0..ingredients {
                e.holder_set(&stacks.remaps().item)?;
            }
        }
        e.bytes(1)?;
    }
    Ok(())
}

pub fn recipe_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let kind = u16::try_from(e.read::<VarInt>()?.value().0)
        .ok()
        .and_then(RecipeDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    let slots = match kind {
        RecipeDisplayType::CraftingShapeless => e.read::<VarInt>()?.value().0.saturating_add(2),
        RecipeDisplayType::CraftingShaped => {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            e.read::<VarInt>()?.value().0.saturating_add(2)
        }
        RecipeDisplayType::Furnace => 4,
        RecipeDisplayType::Stonecutter => 3,
        RecipeDisplayType::Smithing => 5,
    };
    for _ in 0..slots {
        (rules.slot_display)(rules, stacks, e, MAX_NESTING)?;
    }
    if kind == RecipeDisplayType::Furnace {
        e.read::<VarInt>()?;
        e.bytes(4)?;
    }
    Ok(())
}

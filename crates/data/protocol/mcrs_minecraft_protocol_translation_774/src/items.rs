use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::stack::{StackRules, StackWalk, Stacks};
use mcrs_minecraft_protocol_translation_776::{
    advancements, container_content, equipment, merchant_offers, recipe_book_add, recipe_display,
    recipes,
};
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::{
    BudgetKind, Editor, HopContext, MALFORMED, Records, SessionState, TranslateError,
};

use crate::registry_ids::v774::data_component_type::POTION_CONTENTS;
use crate::stack::{self, RULES_774};

const SLOT_LEN: usize = 2;

const EMPTY: i32 = 0;
const ANY_FUEL: i32 = 1;
const WITH_ANY_POTION: i32 = 2;
const ONLY_WITH_COMPONENT: i32 = 3;
const ITEM: i32 = 4;
const ITEM_STACK: i32 = 5;
const TAG: i32 = 6;
const DYED: i32 = 7;
const SMITHING_TRIM: i32 = 8;
const WITH_REMAINDER: i32 = 9;
const COMPOSITE: i32 = 10;

const OLDER_ITEM: i32 = 2;
const OLDER_ITEM_STACK: i32 = 3;
const OLDER_TAG: i32 = 4;
const OLDER_SMITHING_TRIM: i32 = 5;
const OLDER_WITH_REMAINDER: i32 = 6;
const OLDER_COMPOSITE: i32 = 7;

const ONE: VarInt = VarInt(1);
const NONE: VarInt = VarInt(0);
const PRESENT: u8 = 1;
const ABSENT: [u8; 3] = [0; 3];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut stacks = Stacks::new(
        &hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    let stacks = &mut stacks;
    if id == source::MERCHANT_OFFERS {
        let scratch = &mut session.scratch;
        out.edit(&mut session.edits, target::MERCHANT_OFFERS, body, |e| {
            merchant_offers(&RULES_774, stacks, e, scratch)
        })?;
        return Ok(true);
    }
    let (packet, walk): (i32, StackWalk) = match id {
        source::SET_CURSOR_ITEM => (target::SET_CURSOR_ITEM, stack::down),
        source::SET_PLAYER_INVENTORY => (target::SET_PLAYER_INVENTORY, player_inventory),
        source::SET_EQUIPMENT => (target::SET_EQUIPMENT, |stacks, e| {
            equipment(&RULES_774, stacks, e)
        }),
        source::CONTAINER_SET_CONTENT => (target::CONTAINER_SET_CONTENT, |stacks, e| {
            container_content(&RULES_774, stacks, e)
        }),
        source::CONTAINER_SET_SLOT => (target::CONTAINER_SET_SLOT, container_slot),
        source::UPDATE_RECIPES => (target::UPDATE_RECIPES, |stacks, e| {
            recipes(&RULES_774, stacks, e)
        }),
        source::RECIPE_BOOK_ADD => (target::RECIPE_BOOK_ADD, |stacks, e| {
            recipe_book_add(&RULES_774, stacks, e)
        }),
        source::PLACE_GHOST_RECIPE => (target::PLACE_GHOST_RECIPE, ghost_recipe),
        source::UPDATE_ADVANCEMENTS => (target::UPDATE_ADVANCEMENTS, |stacks, e| {
            advancements(&RULES_774, stacks, e)
        }),
        _ => return Ok(false),
    };
    out.edit(&mut session.edits, packet, body, |e| walk(stacks, e))?;
    Ok(true)
}

pub(crate) fn up(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id != older::SET_CREATIVE_MODE_SLOT {
        return Ok(false);
    }
    let keys = &session.reader_facts.get().registry_keys;
    let mut stacks = Stacks::new(&hop.up, &[], &mut session.counters.pruned);
    out.edit(
        &mut session.edits,
        newer::SET_CREATIVE_MODE_SLOT,
        body,
        |e| {
            e.bytes(SLOT_LEN)?;
            stack::up(&mut stacks, e, keys)?;
            if e.rest().is_empty() {
                Ok(())
            } else {
                Err(MALFORMED)
            }
        },
    )?;
    Ok(true)
}

fn player_inventory(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    stack::down(stacks, e)
}

fn container_slot(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<VarInt>()?;
    e.bytes(SLOT_LEN)?;
    stack::down(stacks, e)
}

fn ghost_recipe(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    recipe_display(&RULES_774, stacks, e)
}

pub(crate) fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let mut peek = e.rest();
    let kind = VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0;
    if kind == WITH_ANY_POTION {
        let inner = VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0;
        if inner == ITEM || inner == ITEM_STACK {
            stacks.count_drop();
            return potions(rules, stacks, e);
        }
    }
    let kind_field = e.read::<VarInt>()?;
    let written = match kind {
        EMPTY | ANY_FUEL => return Ok(()),
        WITH_ANY_POTION => {
            e.remove(&kind_field)?;
            stacks.count_drop();
            return slot_display(rules, stacks, e, depth);
        }
        ONLY_WITH_COMPONENT => {
            e.remove(&kind_field)?;
            stacks.count_drop();
            slot_display(rules, stacks, e, depth)?;
            let component = e.read::<VarInt>()?;
            return e.remove(&component);
        }
        DYED => {
            e.remove(&kind_field)?;
            stacks.count_drop();
            let dye = e.span(|e| slot_display(rules, stacks, e, depth))?;
            e.remove(&dye)?;
            return slot_display(rules, stacks, e, depth);
        }
        ITEM => OLDER_ITEM,
        ITEM_STACK => OLDER_ITEM_STACK,
        TAG => OLDER_TAG,
        SMITHING_TRIM => OLDER_SMITHING_TRIM,
        WITH_REMAINDER => OLDER_WITH_REMAINDER,
        COMPOSITE => OLDER_COMPOSITE,
        _ => return Err(MALFORMED),
    };
    e.replace(&kind_field, &VarInt(written))?;
    match kind {
        ITEM => e.map_var_int(&stacks.remaps().item).map(drop),
        ITEM_STACK => (rules.template)(stacks, e),
        TAG => e.read::<&[u8]>().map(drop),
        SMITHING_TRIM => {
            slot_display(rules, stacks, e, depth)?;
            slot_display(rules, stacks, e, depth)?;
            e.trim_pattern_holder()
        }
        WITH_REMAINDER => {
            slot_display(rules, stacks, e, depth)?;
            slot_display(rules, stacks, e, depth)
        }
        _ => {
            let listed = e.read::<VarInt>()?.value().0;
            (0..listed).try_for_each(|_| slot_display(rules, stacks, e, depth))
        }
    }
}

fn potions(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let start = e.rest();
    let at = e.between(start, start)?;
    let display = e.span(|e| {
        e.read::<VarInt>()?;
        let inner = e.read::<VarInt>()?.value().0;
        let mut rest = e.rest();
        let item = VarInt::decode(&mut rest).map_err(|_| MALFORMED)?.0;
        if inner == ITEM {
            e.read::<VarInt>()?;
        } else {
            (rules.template)(stacks, e)?;
        }
        Ok(item)
    })?;
    let remaps = stacks.remaps();
    let item = u32::try_from(*display.value()).map_err(|_| MALFORMED)?;
    let item = remaps.item.wire(item)?;
    let potions = remaps
        .potion
        .to()
        .domain_len(remaps.potion.domain())
        .ok_or(TranslateError::Internal)?;
    let potions = i32::try_from(potions).map_err(|_| TranslateError::Internal)?;
    e.remove(&display)?;
    e.insert(&at, &(VarInt(OLDER_COMPOSITE), VarInt(potions)))?;
    let stack = [
        VarInt(OLDER_ITEM_STACK),
        ONE,
        VarInt(item),
        ONE,
        NONE,
        VarInt(i32::from(POTION_CONTENTS)),
    ];
    (0..potions).try_for_each(|potion| e.insert(&at, &(stack, PRESENT, VarInt(potion), ABSENT)))
}

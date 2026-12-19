use mcrs_minecraft_protocol_translation_776::stack::{StackWalk, Stacks};
use mcrs_minecraft_protocol_translation_776::{
    advancements, container_content, equipment, merchant_offers, recipe_book_add, recipe_display,
    recipes,
};
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, HopContext, MALFORMED, Records, SessionState, TranslateError,
};

use crate::stack::{self, RULES_775};

const SLOT_LEN: usize = 2;

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut stacks = Stacks::new(
        &hop.down,
        &session.holder_ids,
        &mut session.counters.degraded,
    );
    let stacks = &mut stacks;
    if id == source::MERCHANT_OFFERS {
        let scratch = &mut session.scratch;
        out.rewrite(target::MERCHANT_OFFERS, body, |c| {
            merchant_offers(&RULES_775, stacks, c, scratch)
        })?;
        return Ok(true);
    }
    let (packet, walk): (i32, StackWalk) = match id {
        source::SET_CURSOR_ITEM => (target::SET_CURSOR_ITEM, stack::down),
        source::SET_PLAYER_INVENTORY => (target::SET_PLAYER_INVENTORY, player_inventory),
        source::SET_EQUIPMENT => (target::SET_EQUIPMENT, |stacks, c| {
            equipment(&RULES_775, stacks, c)
        }),
        source::CONTAINER_SET_CONTENT => (target::CONTAINER_SET_CONTENT, |stacks, c| {
            container_content(&RULES_775, stacks, c)
        }),
        source::CONTAINER_SET_SLOT => (target::CONTAINER_SET_SLOT, container_slot),
        source::UPDATE_RECIPES => (target::UPDATE_RECIPES, |stacks, c| {
            recipes(&RULES_775, stacks, c)
        }),
        source::RECIPE_BOOK_ADD => (target::RECIPE_BOOK_ADD, |stacks, c| {
            recipe_book_add(&RULES_775, stacks, c)
        }),
        source::PLACE_GHOST_RECIPE => (target::PLACE_GHOST_RECIPE, ghost_recipe),
        source::UPDATE_ADVANCEMENTS => (target::UPDATE_ADVANCEMENTS, |stacks, c| {
            advancements(&RULES_775, stacks, c)
        }),
        _ => return Ok(false),
    };
    out.rewrite(packet, body, |c| walk(stacks, c))?;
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
    let mut stacks = Stacks::new(&hop.up, &[], &mut session.counters.pruned);
    out.rewrite(newer::SET_CREATIVE_MODE_SLOT, body, |c| {
        c.bytes(SLOT_LEN)?;
        stack::up(&mut stacks, c)?;
        if c.rest().is_empty() {
            Ok(())
        } else {
            Err(MALFORMED)
        }
    })?;
    Ok(true)
}

fn player_inventory(stacks: &mut Stacks<'_>, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    c.var_int()?;
    stack::down(stacks, c)
}

fn container_slot(stacks: &mut Stacks<'_>, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    c.var_int()?;
    c.var_int()?;
    c.bytes(SLOT_LEN)?;
    stack::down(stacks, c)
}

fn ghost_recipe(stacks: &mut Stacks<'_>, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    c.var_int()?;
    recipe_display(&RULES_775, stacks, c)
}

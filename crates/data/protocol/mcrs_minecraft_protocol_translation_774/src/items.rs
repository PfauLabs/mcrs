use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::stack::{StackWalk, Stacks};
use mcrs_minecraft_protocol_translation_776::{
    advancements, container_content, equipment, merchant_offers, recipe_book_add, recipe_display,
    recipes,
};
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Records, SessionState, TranslateError,
};

use crate::stack::{self, RULES_774};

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

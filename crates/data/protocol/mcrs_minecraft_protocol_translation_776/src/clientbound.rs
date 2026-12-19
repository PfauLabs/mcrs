use alloc::vec::Vec;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;

use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol::wire::MAX_NESTING;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    BudgetKind, Domain, Editor, Edits, HopContext, MALFORMED, Part, Records, Registry, Remap,
    Remaps, SessionState, TextPacket, TranslateError, map_section_updates, sound_holder,
};
use mcrs_minecraft_recipe_key::recipe_display_keys::RecipeDisplayType;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

use crate::body::HOVERS;
use crate::chunk::bit_set;
use crate::data::registry_ids::v777 as newer;
use crate::stack::{AdvancementPosition, StackRules, Stacks, TagForm};
use crate::stack_edit::RULES_776;
use crate::{commands, entity, particle, stack_edit};

const NO_GAME_MODE: u8 = 0xFF;
const BLOCK_EVENT_HEAD: usize = 10;
const ADVANCEMENT_BACKGROUND: i32 = 1;
const ADVANCEMENT_POSITION: usize = 8;
const MERCHANT_OFFER_TAIL: usize = 25;
const MORE_EQUIPMENT: u8 = 0x80;
const CUSTOM_STAT: &str = "minecraft:custom_stat";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";

const ANIMATE_MAIN_HAND: u8 = 0;
const ANIMATE_OFF_HAND: u8 = 3;

const WAX_EVENT: i32 = 3003;
const WAX_COUNT: i32 = 4;
const WAX_SPREAD: f32 = 0.35;
const BLOCK_STATE_EVENTS: [i32; 2] = [2001, 3008];
const DROPPED_EVENTS: [i32; 9] = [1053, 1054, 2014, 2015, 2016, 2017, 2018, 2019, 2020];

struct Animation {
    source: u8,
    target: u8,
}

const ANIMATIONS: [Animation; 3] = [
    Animation {
        source: 0,
        target: 2,
    },
    Animation {
        source: 1,
        target: 4,
    },
    Animation {
        source: 2,
        target: 5,
    },
];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    match id {
        source::LOGIN => out
            .edit(&mut session.edits, target::LOGIN, body, |e| {
                login_head(e)?;
                spawn_info(e)
            })
            .map(|()| true),
        source::RESPAWN => out
            .edit(&mut session.edits, target::RESPAWN, body, spawn_info)
            .map(|()| true),
        source::ENTITY_POSITION_SYNC => entity::position_sync(session, body, out),
        source::MOVE_ENTITY_POS => {
            entity::relative_move(&mut session.edits, entity::Move::Pos, body, out)
        }
        source::MOVE_ENTITY_POS_ROT => {
            entity::relative_move(&mut session.edits, entity::Move::PosRot, body, out)
        }
        source::MOVE_ENTITY_ROT => {
            entity::relative_move(&mut session.edits, entity::Move::Rot, body, out)
        }
        source::ADD_ENTITY => entity::add_entity(down, &mut session.edits, body, out),
        source::SET_ENTITY_DATA => entity::entity_data(hop, session, body, out),
        source::LEVEL_PARTICLES => particle::level_particles(hop, session, body, out),
        source::EXPLODE => {
            let (play_sound, body) = body.split_last().ok_or(MALFORMED)?;
            let mut stacks = Stacks::new(down, &[], &mut session.counters.degraded);
            out.edit(&mut session.edits, target::EXPLODE, body, |e| {
                explosion(hop, &mut stacks, *play_sound, e)
            })
            .map(|()| true)
        }
        source::SWING_ANIMATION => swing(session, body, out),
        source::ANIMATE => animate(session, body, out),
        source::LEVEL_EVENT => level_event(down, session, body, out),
        source::BLOCK_UPDATE => out
            .edit(&mut session.edits, target::BLOCK_UPDATE, body, |e| {
                e.bytes(8)?;
                e.map_var_int(&down.block_state).map(drop)
            })
            .map(|()| true),
        source::SECTION_BLOCKS_UPDATE => out
            .edit(
                &mut session.edits,
                target::SECTION_BLOCKS_UPDATE,
                body,
                |e| map_section_updates(e, &down.block_state),
            )
            .map(|()| true),
        source::BLOCK_EVENT => out
            .edit(&mut session.edits, target::BLOCK_EVENT, body, |e| {
                e.bytes(BLOCK_EVENT_HEAD)?;
                e.map_var_int(&down.block).map(drop)
            })
            .map(|()| true),
        source::SOUND | source::SOUND_ENTITY => {
            let sound = if id == source::SOUND {
                target::SOUND
            } else {
                target::SOUND_ENTITY
            };
            out.edit(&mut session.edits, sound, body, |e| {
                map_sound(e, &down.sound_event)
            })
            .map(|()| true)
        }
        source::PLAYER_CHAT => player_chat(session, body, out),
        source::UPDATE_ADVANCEMENTS => update_advancements(down, session, body, out),
        source::COMMANDS => commands::down(hop, session, body, out),
        source::DEBUG_BLOCK_VALUE
        | source::DEBUG_CHUNK_VALUE
        | source::DEBUG_ENTITY_VALUE
        | source::DEBUG_EVENT => {
            session.count_drop();
            Ok(true)
        }
        _ => match text_packet(id) {
            Some((target, layout)) => {
                match HOVERS.rewrite(out, &mut session.edits, target, layout, body)? {
                    Some(degraded) => {
                        session.count_degraded(degraded);
                        Ok(true)
                    }
                    None => Ok(false),
                }
            }
            None => items(hop, session, id, body, out),
        },
    }
}

fn text_packet(id: i32) -> Option<(i32, TextPacket)> {
    let packet = match id {
        source::SYSTEM_CHAT => (target::SYSTEM_CHAT, TextPacket::Text),
        source::SET_ACTION_BAR_TEXT => (target::SET_ACTION_BAR_TEXT, TextPacket::Text),
        source::SET_TITLE_TEXT => (target::SET_TITLE_TEXT, TextPacket::Text),
        source::SET_SUBTITLE_TEXT => (target::SET_SUBTITLE_TEXT, TextPacket::Text),
        source::DISCONNECT => (target::DISCONNECT, TextPacket::Text),
        source::TAB_LIST => (target::TAB_LIST, TextPacket::TabList),
        source::PLAYER_COMBAT_KILL => (target::PLAYER_COMBAT_KILL, TextPacket::CombatKill),
        source::OPEN_SCREEN => (target::OPEN_SCREEN, TextPacket::OpenScreen),
        source::DISGUISED_CHAT => (target::DISGUISED_CHAT, TextPacket::DisguisedChat),
        source::SET_PLAYER_TEAM => (target::SET_PLAYER_TEAM, TextPacket::Team),
        source::PLAYER_INFO_UPDATE => (target::PLAYER_INFO_UPDATE, TextPacket::PlayerInfoUpdate),
        source::COMMAND_SUGGESTIONS => {
            (target::COMMAND_SUGGESTIONS, TextPacket::CommandSuggestions)
        }
        source::SERVER_LINKS => (target::SERVER_LINKS, TextPacket::ServerLinks),
        source::SHOW_DIALOG => (target::SHOW_DIALOG, TextPacket::DialogHolder),
        source::BOSS_EVENT => (target::BOSS_EVENT, TextPacket::BossEvent),
        source::SET_OBJECTIVE => (target::SET_OBJECTIVE, TextPacket::Objective),
        source::SET_SCORE => (target::SET_SCORE, TextPacket::Score),
        source::SERVER_DATA => (target::SERVER_DATA, TextPacket::Text),
        source::RESOURCE_PACK_PUSH => (target::RESOURCE_PACK_PUSH, TextPacket::ResourcePackPush),
        source::TEST_INSTANCE_BLOCK_STATUS => {
            (target::TEST_INSTANCE_BLOCK_STATUS, TextPacket::Text)
        }
        _ => return None,
    };
    Some(packet)
}

fn items(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    let mut stacks = Stacks::new(down, &[], &mut session.counters.degraded);
    let stacks = &mut stacks;
    let edits = &mut session.edits;
    let written = match id {
        source::SET_CURSOR_ITEM => out.edit(edits, target::SET_CURSOR_ITEM, body, |e| {
            stack_edit::down(stacks, e)
        }),
        source::SET_PLAYER_INVENTORY => out.edit(edits, target::SET_PLAYER_INVENTORY, body, |e| {
            e.read::<VarInt>()?;
            stack_edit::down(stacks, e)
        }),
        source::SET_EQUIPMENT => out.edit(edits, target::SET_EQUIPMENT, body, |e| {
            equipment(&RULES_776, stacks, e)
        }),
        source::CONTAINER_SET_CONTENT => {
            out.edit(edits, target::CONTAINER_SET_CONTENT, body, |e| {
                container_content(&RULES_776, stacks, e)
            })
        }
        source::CONTAINER_SET_SLOT => out.edit(edits, target::CONTAINER_SET_SLOT, body, |e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            e.bytes(2)?;
            stack_edit::down(stacks, e)
        }),
        source::MERCHANT_OFFERS => out.edit(edits, target::MERCHANT_OFFERS, body, |e| {
            merchant_offers(&RULES_776, stacks, e, &mut session.scratch)
        }),
        source::UPDATE_RECIPES => out.edit(edits, target::UPDATE_RECIPES, body, |e| {
            recipes(&RULES_776, stacks, e)
        }),
        source::RECIPE_BOOK_ADD => out.edit(edits, target::RECIPE_BOOK_ADD, body, |e| {
            recipe_book_add(&RULES_776, stacks, e)
        }),
        source::PLACE_GHOST_RECIPE => out.edit(edits, target::PLACE_GHOST_RECIPE, body, |e| {
            e.read::<VarInt>()?;
            recipe_display(&RULES_776, stacks, e)
        }),
        source::AWARD_STATS => return award_stats(hop, session, body, out),
        source::MAP_ITEM_DATA => return map_item_data(hop, session, body, out),
        _ => return Ok(false),
    };
    written.map(|()| true)
}

fn login_head(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.bytes(5)?;
    let dimensions = e.read::<VarInt>()?.value().0;
    for _ in 0..dimensions {
        e.read::<&[u8]>()?;
    }
    for _ in 0..3 {
        e.read::<VarInt>()?;
    }
    e.bytes(3).map(drop)
}

fn spawn_info(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<&[u8]>()?;
    e.bytes(size_of::<i64>())?;
    let modes = e.span(|e| {
        let game_mode = u8::try_from(e.read::<VarInt>()?.value().0).map_err(|_| MALFORMED)?;
        let previous = match e.read::<VarInt>()?.value().0 {
            0 => NO_GAME_MODE,
            stored => u8::try_from(stored - 1).map_err(|_| MALFORMED)?,
        };
        Ok([game_mode, previous])
    })?;
    let value = *modes.value();
    e.replace(&modes, &value)
}

fn swing(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let action = match VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0 {
        0 => ANIMATE_MAIN_HAND,
        1 => ANIMATE_OFF_HAND,
        _ => {
            session.count_drop();
            return Ok(true);
        }
    };
    animation(out, &mut session.edits, entity, action).map(|()| true)
}

fn animate(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let action = u8::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let Some(row) = ANIMATIONS.iter().find(|row| row.source == action) else {
        session.count_drop();
        return Ok(true);
    };
    animation(out, &mut session.edits, entity, row.target).map(|()| true)
}

fn animation(
    out: &mut Records<'_>,
    edits: &mut Edits,
    entity: i32,
    action: u8,
) -> Result<(), TranslateError> {
    out.edit(edits, target::ANIMATE, &[], |e| {
        let here = e.here();
        e.insert(&here, &(VarInt(entity), action))
    })
}

fn level_event(
    down: &Remaps,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let event = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    let position = <[u8; 8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    let data = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    if DROPPED_EVENTS.contains(&event) {
        session.count_drop();
        return Ok(true);
    }
    if event == WAX_EVENT {
        let [x, y, z] = block_center(i64::from_be_bytes(position));
        particle::burst(
            out,
            &mut session.edits,
            particle::Burst {
                particle: particle::WAX_ON,
                at: [x, y, z],
                spread: [WAX_SPREAD; 3],
                speed: 0.0,
                count: WAX_COUNT,
            },
        )?;
        return Ok(true);
    }
    let data = if BLOCK_STATE_EVENTS.contains(&event) {
        let state = u32::try_from(data).map_err(|_| MALFORMED)?;
        i32::try_from(down.block_state.map(state)?).map_err(|_| TranslateError::Internal)?
    } else {
        data
    };
    out.edit(&mut session.edits, target::LEVEL_EVENT, body, |e| {
        e.bytes(size_of::<i32>())?;
        e.bytes(position.len())?;
        let source = e.read::<i32>()?;
        if *source.value() != data {
            e.replace(&source, &data)?;
        }
        Ok(())
    })?;
    Ok(true)
}

fn block_center(position: i64) -> [f64; 3] {
    let x = position >> 38;
    let y = (position << 52) >> 52;
    let z = (position << 26) >> 38;
    [x, y, z].map(|axis| axis as f64 + 0.5)
}

fn explosion(
    hop: &HopContext,
    stacks: &mut Stacks<'_>,
    play_sound: u8,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(32)?;
    if e.read::<u8>()?.value() != &0 {
        e.bytes(24)?;
    }
    particle::particle(stacks, e)?;
    let sound = e.span(|e| map_sound(e, &hop.down.sound_event))?;
    if play_sound == 0 {
        let empty = hop.older.empty_sound().ok_or(TranslateError::Internal)?;
        let holder =
            i32::try_from(empty.saturating_add(1)).map_err(|_| TranslateError::Internal)?;
        e.replace(&sound, &VarInt(holder))?;
    }
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle::particle(stacks, e)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

fn player_chat(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::PLAYER_CHAT, body, |e| {
        degraded = HOVERS.player_chat(e, bit_set)?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(true)
}

fn update_advancements(
    down: &Remaps,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut stacks = Stacks::new(down, &[], &mut session.counters.degraded);
    out.edit(&mut session.edits, target::UPDATE_ADVANCEMENTS, body, |e| {
        advancements(&RULES_776, &mut stacks, e)
    })
    .map(|()| true)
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
            let title = e.read::<WireNbt>()?;
            let title = rules.hovers.text(e, &title)?;
            let description = e.read::<WireNbt>()?;
            let description = rules.hovers.text(e, &description)?;
            stacks.count_drops(title.saturating_add(description));
            (rules.template)(stacks, e)?;
            e.read::<VarInt>()?;
            if e.read::<i32>()?.value() & ADVANCEMENT_BACKGROUND != 0 {
                e.read::<&[u8]>()?;
            }
            if rules.advancement == AdvancementPosition::InDisplay {
                e.bytes(ADVANCEMENT_POSITION)?;
            }
        }
        if rules.advancement == AdvancementPosition::InDisplay {
            requirements(e)?;
            e.bytes(1)?;
            continue;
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
        slot_display(rules, stacks, e, MAX_NESTING)?;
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
        slot_display(rules, stacks, e, MAX_NESTING)?;
    }
    if kind == RecipeDisplayType::Furnace {
        e.read::<VarInt>()?;
        e.bytes(4)?;
    }
    Ok(())
}

fn slot_display(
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
            stacks.count_drop();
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

fn award_stats(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    let custom = Registry::named(CUSTOM_STAT).ok_or(TranslateError::Internal)?;
    let custom = Remap::new(hop.newer, hop.older, Domain::Registry(custom))
        .map_err(|_| TranslateError::Internal)?;
    let mut input = body;
    let entries = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let mut kept: Vec<(i32, u32, i32)> = Vec::new();
    for _ in 0..entries {
        let stat_type = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let value = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
            .map_err(|_| MALFORMED)?;
        let amount = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let kind = u16::try_from(stat_type)
            .ok()
            .and_then(StatType::from_protocol_id)
            .ok_or(MALFORMED)?;
        let mapped = match kind {
            StatType::Mined => down.block.get(value),
            StatType::Crafted
            | StatType::Used
            | StatType::Broken
            | StatType::PickedUp
            | StatType::Dropped => down.item.get(value),
            StatType::Killed | StatType::KilledBy => down.entity_type.get(value),
            StatType::Custom => custom.get(if value == newer::custom_stat::SLEEP_IN_STRAW_BED {
                newer::custom_stat::SLEEP_IN_BED
            } else {
                value
            }),
        };
        let Some(mapped) = mapped else { continue };
        match kept
            .iter_mut()
            .find(|entry| entry.0 == stat_type && entry.1 == mapped)
        {
            Some(entry) => entry.2 = entry.2.saturating_add(amount),
            None => kept.push((stat_type, mapped, amount)),
        }
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.edit(&mut session.edits, target::AWARD_STATS, &[], |e| {
        let here = e.here();
        let entries = i32::try_from(kept.len()).map_err(|_| TranslateError::Internal)?;
        e.insert(&here, &VarInt(entries))?;
        for (stat_type, mapped, amount) in &kept {
            let mapped = i32::try_from(*mapped).map_err(|_| TranslateError::Internal)?;
            e.insert(
                &here,
                &(VarInt(*stat_type), VarInt(mapped), VarInt(*amount)),
            )?;
        }
        Ok(())
    })?;
    Ok(true)
}

fn map_item_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let decoration = Registry::named(MAP_DECORATION_TYPE).ok_or(TranslateError::Internal)?;
    let decoration = Remap::new(hop.newer, hop.older, Domain::Registry(decoration))
        .map_err(|_| TranslateError::Internal)?;
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::MAP_ITEM_DATA, body, |e| {
        degraded = HOVERS.map_item_data(e, |e| e.map_var_int(&decoration).map(drop))?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(true)
}

pub fn map_sound(e: &mut Editor<'_, '_>, remap: &Remap) -> Result<(), TranslateError> {
    let holder = e.read::<VarInt>()?;
    if holder.value().0 == 0 {
        let length = e.length()?;
        e.bytes(*length.value())?;
        if e.read::<u8>()?.value() != &0 {
            e.bytes(4)?;
        }
        return Ok(());
    }
    let id = u32::try_from(holder.value().0.wrapping_sub(1)).map_err(|_| MALFORMED)?;
    e.replace(&holder, &sound_holder(remap, id)?)
}

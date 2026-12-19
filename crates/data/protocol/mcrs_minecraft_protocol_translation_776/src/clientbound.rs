use alloc::vec::Vec;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol::wire::MAX_NESTING;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    BudgetKind, Cursor, Domain, Editor, HopContext, MALFORMED, Records, Registry, Remap, Remaps,
    SessionState, TextPacket, TranslateError, map_section_updates, read_array, read_i32,
    read_var_int, sound_holder,
};
use mcrs_minecraft_recipe_key::recipe_display_keys::RecipeDisplayType;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

use crate::body::HOVERS;
use crate::chunk::bit_set;
use crate::data::registry_ids::v777 as newer;
use crate::stack::{self, AdvancementPosition, RULES_776, StackRules, Stacks, TagForm};
use crate::{commands, entity, particle};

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
            .rewrite(target::LOGIN, body, |c| {
                login_head(c)?;
                spawn_info(c)
            })
            .map(|()| true),
        source::RESPAWN => out
            .rewrite(target::RESPAWN, body, spawn_info)
            .map(|()| true),
        source::ENTITY_POSITION_SYNC => entity::position_sync(session, body, out),
        source::MOVE_ENTITY_POS => entity::relative_move(entity::Move::Pos, body, out),
        source::MOVE_ENTITY_POS_ROT => entity::relative_move(entity::Move::PosRot, body, out),
        source::MOVE_ENTITY_ROT => entity::relative_move(entity::Move::Rot, body, out),
        source::ADD_ENTITY => entity::add_entity(down, body, out),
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
            .rewrite(target::BLOCK_UPDATE, body, |c| {
                c.bytes(8)?;
                c.map_var_int(&down.block_state).map(drop)
            })
            .map(|()| true),
        source::SECTION_BLOCKS_UPDATE => out
            .rewrite(target::SECTION_BLOCKS_UPDATE, body, |c| {
                map_section_updates(c, &down.block_state)
            })
            .map(|()| true),
        source::BLOCK_EVENT => out
            .rewrite(target::BLOCK_EVENT, body, |c| {
                c.bytes(BLOCK_EVENT_HEAD)?;
                c.map_var_int(&down.block).map(drop)
            })
            .map(|()| true),
        source::SOUND => out
            .rewrite(target::SOUND, body, |c| map_sound(c, &down.sound_event))
            .map(|()| true),
        source::SOUND_ENTITY => out
            .rewrite(target::SOUND_ENTITY, body, |c| {
                map_sound(c, &down.sound_event)
            })
            .map(|()| true),
        source::PLAYER_CHAT => {
            let mut degraded = 0u64;
            out.rewrite(target::PLAYER_CHAT, body, |c| {
                degraded = HOVERS.player_chat(c, bit_set)?;
                Ok(())
            })?;
            session.count_degraded(degraded);
            Ok(true)
        }
        source::UPDATE_ADVANCEMENTS => {
            let mut stacks = Stacks::new(down, &[], &mut session.counters.degraded);
            out.rewrite(target::UPDATE_ADVANCEMENTS, body, |c| {
                advancements(&RULES_776, &mut stacks, c)
            })
            .map(|()| true)
        }
        source::COMMANDS => commands::down(hop, session, body, out),
        source::DEBUG_BLOCK_VALUE
        | source::DEBUG_CHUNK_VALUE
        | source::DEBUG_ENTITY_VALUE
        | source::DEBUG_EVENT => {
            session.count_drop();
            Ok(true)
        }
        _ => match text_packet(id) {
            Some((target, layout)) => match HOVERS.rewrite(out, target, layout, body)? {
                Some(degraded) => {
                    session.count_degraded(degraded);
                    Ok(true)
                }
                None => Ok(false),
            },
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
    let rules = &RULES_776;
    let mut stacks = Stacks::new(down, &[], &mut session.counters.degraded);
    let stacks = &mut stacks;
    let written = match id {
        source::SET_CURSOR_ITEM => {
            out.rewrite(target::SET_CURSOR_ITEM, body, |c| stack::down(stacks, c))
        }
        source::SET_PLAYER_INVENTORY => out.rewrite(target::SET_PLAYER_INVENTORY, body, |c| {
            c.var_int()?;
            stack::down(stacks, c)
        }),
        source::SET_EQUIPMENT => {
            out.rewrite(target::SET_EQUIPMENT, body, |c| equipment(rules, stacks, c))
        }
        source::CONTAINER_SET_CONTENT => out.rewrite(target::CONTAINER_SET_CONTENT, body, |c| {
            container_content(rules, stacks, c)
        }),
        source::CONTAINER_SET_SLOT => out.rewrite(target::CONTAINER_SET_SLOT, body, |c| {
            c.var_int()?;
            c.var_int()?;
            c.bytes(2)?;
            stack::down(stacks, c)
        }),
        source::MERCHANT_OFFERS => out.rewrite(target::MERCHANT_OFFERS, body, |c| {
            merchant_offers(rules, stacks, c, &mut session.scratch)
        }),
        source::UPDATE_RECIPES => {
            out.rewrite(target::UPDATE_RECIPES, body, |c| recipes(rules, stacks, c))
        }
        source::RECIPE_BOOK_ADD => out.rewrite(target::RECIPE_BOOK_ADD, body, |c| {
            recipe_book_add(rules, stacks, c)
        }),
        source::PLACE_GHOST_RECIPE => out.rewrite(target::PLACE_GHOST_RECIPE, body, |c| {
            c.var_int()?;
            recipe_display(rules, stacks, c)
        }),
        source::AWARD_STATS => return award_stats(hop, body, out),
        source::MAP_ITEM_DATA => return map_item_data(hop, session, body, out),
        _ => return Ok(false),
    };
    written.map(|()| true)
}

fn login_head(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    c.bytes(5)?;
    let dimensions = c.var_int()?;
    for _ in 0..dimensions {
        c.string()?;
    }
    for _ in 0..3 {
        c.var_int()?;
    }
    c.bytes(3).map(drop)
}

fn spawn_info(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    c.var_int()?;
    c.string()?;
    c.bytes(size_of::<i64>())?;
    let at = c.at();
    let game_mode = u8::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
    let previous = match c.var_int()? {
        0 => NO_GAME_MODE,
        stored => u8::try_from(stored - 1).map_err(|_| MALFORMED)?,
    };
    c.cut(at)?;
    c.put(&[game_mode, previous])
}

fn swing(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    let action = match read_var_int(&mut input)? {
        0 => ANIMATE_MAIN_HAND,
        1 => ANIMATE_OFF_HAND,
        _ => {
            session.count_drop();
            return Ok(true);
        }
    };
    animation(out, entity, action).map(|()| true)
}

fn animate(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    let [action] = read_array(&mut input)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let Some(row) = ANIMATIONS.iter().find(|row| row.source == action) else {
        session.count_drop();
        return Ok(true);
    };
    animation(out, entity, row.target).map(|()| true)
}

fn animation(out: &mut Records<'_>, entity: i32, action: u8) -> Result<(), TranslateError> {
    out.packet(target::ANIMATE, |buf| {
        buf.put_encoded(&VarInt(entity))?;
        buf.put(&[action])?;
        Ok(())
    })
}

fn level_event(
    down: &Remaps,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let event = read_i32(&mut input)?;
    let position = read_array::<8>(&mut input)?;
    let data = read_i32(&mut input)?;
    if DROPPED_EVENTS.contains(&event) {
        session.count_drop();
        return Ok(true);
    }
    if event == WAX_EVENT {
        let [x, y, z] = block_center(i64::from_be_bytes(position));
        particle::burst(
            out,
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
    out.packet(target::LEVEL_EVENT, |buf| {
        buf.put(&event.to_be_bytes())?;
        buf.put(&position)?;
        buf.put(&data.to_be_bytes())?;
        buf.put(input)?;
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
    particle::edit_particle(stacks, e)?;
    let sound = e.span(|e| edit_sound(e, &hop.down.sound_event))?;
    if play_sound == 0 {
        let empty = hop.older.empty_sound().ok_or(TranslateError::Internal)?;
        let holder =
            i32::try_from(empty.saturating_add(1)).map_err(|_| TranslateError::Internal)?;
        e.replace(&sound, &VarInt(holder))?;
    }
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle::edit_particle(stacks, e)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

pub fn advancements(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    c.bytes(1)?;
    let added = c.var_int()?;
    for _ in 0..added {
        c.string()?;
        if c.array::<1>()? != [0] {
            c.string()?;
        }
        let displayed = c.array::<1>()? != [0];
        if displayed {
            let title = rules.hovers.text(c)?;
            let description = rules.hovers.text(c)?;
            stacks.count_drops(title.saturating_add(description));
            (rules.template)(stacks, c)?;
            c.var_int()?;
            let flags = i32::from_be_bytes(c.array()?);
            if flags & ADVANCEMENT_BACKGROUND != 0 {
                c.string()?;
            }
            if rules.advancement == AdvancementPosition::InDisplay {
                c.bytes(ADVANCEMENT_POSITION)?;
            }
        }
        if rules.advancement == AdvancementPosition::InDisplay {
            requirements(c)?;
            c.bytes(1)?;
            continue;
        }
        let at = c.mark();
        requirements(c)?;
        c.bytes(1)?;
        if displayed {
            let from = c.mark();
            c.bytes(ADVANCEMENT_POSITION)?;
            c.insert(at, from)?;
        } else {
            let position = c.at();
            c.bytes(ADVANCEMENT_POSITION)?;
            c.cut(position)?;
        }
    }
    Ok(())
}

fn requirements(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let requirements = c.var_int()?;
    for _ in 0..requirements {
        let alternatives = c.var_int()?;
        for _ in 0..alternatives {
            c.string()?;
        }
    }
    Ok(())
}

pub fn equipment(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    c.var_int()?;
    loop {
        let [slot] = c.array()?;
        (rules.stack)(stacks, c)?;
        if slot & MORE_EQUIPMENT == 0 {
            return Ok(());
        }
    }
}

pub fn container_content(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    c.var_int()?;
    c.var_int()?;
    let slots = c.var_int()?;
    for _ in 0..slots {
        (rules.stack)(stacks, c)?;
    }
    (rules.stack)(stacks, c)
}

pub fn merchant_offers(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    c.var_int()?;
    let offers = c.var_int()?;
    for _ in 0..offers {
        cost(rules, stacks, c, scratch)?;
        (rules.stack)(stacks, c)?;
        if c.array::<1>()? != [0] {
            cost(rules, stacks, c, scratch)?;
        }
        c.bytes(MERCHANT_OFFER_TAIL)?;
    }
    Ok(())
}

fn cost(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    c.map_var_int(&stacks.remaps().item)?;
    c.var_int()?;
    (rules.required)(stacks, c, scratch)
}

pub fn recipes(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let sets = c.var_int()?;
    for _ in 0..sets {
        c.string()?;
        let items = c.var_int()?;
        for _ in 0..items {
            c.map_var_int(&stacks.remaps().item)?;
        }
    }
    let recipes = c.var_int()?;
    for _ in 0..recipes {
        c.holder_set(&stacks.remaps().item)?;
        slot_display(rules, stacks, c, MAX_NESTING)?;
    }
    Ok(())
}

pub fn recipe_book_add(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let entries = c.var_int()?;
    for _ in 0..entries {
        c.var_int()?;
        recipe_display(rules, stacks, c)?;
        c.var_int()?;
        c.var_int()?;
        if c.array::<1>()? != [0] {
            let ingredients = c.var_int()?;
            for _ in 0..ingredients {
                c.holder_set(&stacks.remaps().item)?;
            }
        }
        c.bytes(1)?;
    }
    Ok(())
}

pub fn recipe_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let kind = u16::try_from(c.var_int()?)
        .ok()
        .and_then(RecipeDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    let slots = match kind {
        RecipeDisplayType::CraftingShapeless => c.var_int()?.saturating_add(2),
        RecipeDisplayType::CraftingShaped => {
            c.var_int()?;
            c.var_int()?;
            c.var_int()?.saturating_add(2)
        }
        RecipeDisplayType::Furnace => 4,
        RecipeDisplayType::Stonecutter => 3,
        RecipeDisplayType::Smithing => 5,
    };
    for _ in 0..slots {
        slot_display(rules, stacks, c, MAX_NESTING)?;
    }
    if kind == RecipeDisplayType::Furnace {
        c.var_int()?;
        c.bytes(4)?;
    }
    Ok(())
}

fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let at = c.at();
    let raw = c.var_int()?;
    let kind = u16::try_from(raw)
        .ok()
        .and_then(SlotDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    if kind == SlotDisplayType::OnlyWithComponent {
        c.cut(at)?;
        let start = c.mark();
        slot_display(rules, stacks, c, depth)?;
        let after = c.at();
        let component = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
        c.cut(after)?;
        let Some(mapped) = (rules.component)(stacks.remaps(), component) else {
            stacks.count_drop();
            return Ok(());
        };
        let from = c.mark();
        c.put_encoded(&VarInt(raw))?;
        c.insert(start, from)?;
        return c.put_encoded(&VarInt(
            i32::try_from(mapped).map_err(|_| TranslateError::Internal)?,
        ));
    }
    if kind == SlotDisplayType::Tag {
        return match rules.tags {
            TagForm::Name => c.string().map(drop),
            TagForm::HolderSet => {
                c.cut(at)?;
                tag_display(stacks.remaps(), c)
            }
        };
    }
    let nested = match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel | SlotDisplayType::Tag => 0,
        SlotDisplayType::WithAnyPotion | SlotDisplayType::OnlyWithComponent => 1,
        SlotDisplayType::Item => return c.map_var_int(&stacks.remaps().item).map(drop),
        SlotDisplayType::ItemStack => return (rules.template)(stacks, c),
        SlotDisplayType::Dyed | SlotDisplayType::SmithingTrim | SlotDisplayType::WithRemainder => 2,
        SlotDisplayType::Composite => c.var_int()?,
    };
    for _ in 0..nested {
        slot_display(rules, stacks, c, depth)?;
    }
    match kind {
        SlotDisplayType::SmithingTrim => c.trim_pattern_holder(),
        _ => Ok(()),
    }
}

fn tag_display(down: &Remaps, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let tag = i32::from(SlotDisplayType::Tag.id().number());
    let at = c.at();
    let listed = c.var_int()?;
    if listed == 0 {
        c.cut(at)?;
        c.put_encoded(&VarInt(tag))?;
        return c.string().map(drop);
    }
    if listed < 0 {
        return Err(MALFORMED);
    }
    let items = listed.checked_sub(1).ok_or(MALFORMED)?;
    c.cut(at)?;
    c.put_encoded(&VarInt(i32::from(SlotDisplayType::Composite.id().number())))?;
    c.put_encoded(&VarInt(items))?;
    for _ in 0..items {
        c.put_encoded(&VarInt(i32::from(SlotDisplayType::Item.id().number())))?;
        c.map_var_int(&down.item)?;
    }
    Ok(())
}

fn award_stats(
    hop: &HopContext,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    let custom = Registry::named(CUSTOM_STAT).ok_or(TranslateError::Internal)?;
    let custom = Remap::new(hop.newer, hop.older, Domain::Registry(custom))
        .map_err(|_| TranslateError::Internal)?;
    let mut input = body;
    let entries = read_var_int(&mut input)?;
    let mut kept: Vec<(i32, u32, i32)> = Vec::new();
    for _ in 0..entries {
        let stat_type = read_var_int(&mut input)?;
        let value = u32::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
        let amount = read_var_int(&mut input)?;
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
    out.packet(target::AWARD_STATS, |buf| {
        buf.put_encoded(&VarInt(
            i32::try_from(kept.len()).map_err(|_| TranslateError::Internal)?,
        ))?;
        for (stat_type, mapped, amount) in &kept {
            buf.put_encoded(&VarInt(*stat_type))?;
            buf.put_encoded(&VarInt(
                i32::try_from(*mapped).map_err(|_| TranslateError::Internal)?,
            ))?;
            buf.put_encoded(&VarInt(*amount))?;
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
    out.rewrite(target::MAP_ITEM_DATA, body, |c| {
        degraded = HOVERS.map_item_data(c, |c| c.map_var_int(&decoration).map(drop))?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(true)
}

fn edit_sound(e: &mut Editor<'_, '_>, remap: &Remap) -> Result<(), TranslateError> {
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

pub fn map_sound(c: &mut Cursor<'_, '_>, remap: &Remap) -> Result<(), TranslateError> {
    let at = c.at();
    let holder = c.var_int()?;
    if holder == 0 {
        c.string()?;
        if c.array::<1>()? != [0] {
            c.bytes(4)?;
        }
        return Ok(());
    }
    c.cut(at)?;
    let id = u32::try_from(holder.wrapping_sub(1)).map_err(|_| MALFORMED)?;
    c.put_sound_holder(remap, id)
}

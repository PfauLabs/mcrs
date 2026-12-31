use alloc::vec::Vec;
use mcrs_minecraft_item_stack_wire::{add_lengths, strip_lengths};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::Budget;
use mcrs_minecraft_protocol::nbt::NetworkTag;
use mcrs_minecraft_protocol::wire::MAX_NESTING;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Plans;
use mcrs_minecraft_protocol_translation_core::Records;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::id_list;
use mcrs_minecraft_protocol_translation_core::id_set;
use mcrs_minecraft_recipe_key::recipe_display_keys::RecipeDisplayType;

use crate::slot_display::display;
use crate::stack::AdvancementPosition;
use crate::stack::StackRules;
use crate::stack::Stacks;
use crate::stack::TrimPattern;
use crate::text::KeySubstitute;
use crate::text::cooldown_group;

const ADVANCEMENT_BACKGROUND: i32 = 1;
const ADVANCEMENT_POSITION: usize = 8;
const MERCHANT_OFFER_TAIL: usize = 25;
const MORE_EQUIPMENT: u8 = 0x80;
const SLOT_LEN: usize = 2;

type ItemWalk = fn(&StackRules, &mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

#[derive(Clone, Copy)]
enum ItemPacket {
    Cooldown,
    MerchantOffers,
    Walk(ItemWalk),
}

#[derive(Clone, Copy)]
pub struct ItemRoute {
    packet: ItemPacket,
    target: i32,
}

pub fn item_route(plans: &Plans, id: i32) -> Result<Option<ItemRoute>, TranslateError> {
    let Ok(native) = plans.native_play().renumber(id) else {
        return Ok(None);
    };
    let packet = match native {
        play_clientbound::COOLDOWN => ItemPacket::Cooldown,
        play_clientbound::MERCHANT_OFFERS => ItemPacket::MerchantOffers,
        play_clientbound::SET_CURSOR_ITEM => ItemPacket::Walk(cursor_item),
        play_clientbound::SET_PLAYER_INVENTORY => ItemPacket::Walk(player_inventory),
        play_clientbound::SET_EQUIPMENT => ItemPacket::Walk(equipment),
        play_clientbound::CONTAINER_SET_CONTENT => ItemPacket::Walk(container_content),
        play_clientbound::CONTAINER_SET_SLOT => ItemPacket::Walk(container_slot),
        play_clientbound::UPDATE_RECIPES => ItemPacket::Walk(recipes),
        play_clientbound::RECIPE_BOOK_ADD => ItemPacket::Walk(recipe_book_add),
        play_clientbound::PLACE_GHOST_RECIPE => ItemPacket::Walk(ghost_recipe),
        play_clientbound::UPDATE_ADVANCEMENTS => ItemPacket::Walk(advancements),
        _ => return Ok(None),
    };
    let target = plans.play_down().renumber(id)?;
    Ok(Some(ItemRoute { packet, target }))
}

pub fn item_packet(
    rules: &StackRules,
    route: ItemRoute,
    stacks: &mut Stacks<'_>,
    rebuilt: &mut Vec<u8>,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(route.target, body, |e| match route.packet {
        ItemPacket::Cooldown => cooldown(rules.nbt.keys, e),
        ItemPacket::MerchantOffers => merchant_offers(rules, stacks, e, rebuilt),
        ItemPacket::Walk(walk) => walk(rules, stacks, e),
    })
}

fn cooldown(keys: &[KeySubstitute], e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let field = e.read::<&str>()?;
    if let Some(substitute) = cooldown_group(keys, field.value()) {
        e.replace(&field, &substitute)?;
    }
    e.read::<VarInt>().map(drop)
}

pub(crate) fn clears_creative_slot(body: &[u8]) -> Result<bool, TranslateError> {
    let mut stack = body.get(SLOT_LEN..).ok_or(MALFORMED)?;
    match VarInt::decode(&mut stack).map_err(|_| MALFORMED)?.0 {
        0 if stack.is_empty() => Ok(true),
        0 => Err(MALFORMED),
        count if count < 0 => Err(MALFORMED),
        _ => Ok(false),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClientStack {
    WithLengths,
    Bare,
}

pub(crate) struct CreativeSlot<'a> {
    pub(crate) packet: i32,
    pub(crate) form: ClientStack,
    pub(crate) body: &'a [u8],
}

pub(crate) fn creative_slot(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    rebuilt: &mut Vec<u8>,
    sent: &CreativeSlot<'_>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let (slot, stack) = sent.body.split_at_checked(SLOT_LEN).ok_or(MALFORMED)?;
    rebuilt.clear();
    rebuilt.extend_from_slice(slot);
    let remaps = stacks.remaps();
    match sent.form {
        ClientStack::WithLengths => {
            strip_lengths(&remaps.from.stacks, stack, rebuilt, &mut Budget::default())?;
        }
        ClientStack::Bare => rebuilt.extend_from_slice(stack),
    }
    let start = out.buf.len();
    out.edit(sent.packet, rebuilt, |e| {
        e.bytes(SLOT_LEN)?;
        rules.up(stacks, e)?;
        if e.rest().is_empty() {
            Ok(())
        } else {
            Err(MALFORMED)
        }
    })?;
    out.rewrite(start, rebuilt, |bare, out| {
        let (slot, stack) = bare.split_at_checked(SLOT_LEN).ok_or(MALFORMED)?;
        out.extend_from_slice(slot);
        add_lengths(&remaps.to.stacks, stack, out, &mut Budget::default())
            .map_err(TranslateError::from)
    })
}

fn cursor_item(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    rules.down(stacks, e)
}

fn player_inventory(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    rules.down(stacks, e)
}

fn container_slot(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<VarInt>()?;
    e.bytes(SLOT_LEN)?;
    rules.down(stacks, e)
}

fn ghost_recipe(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    recipe_display(rules, stacks, e)
}

pub(crate) fn advancements(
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
            let title = e.read::<NetworkTag>()?;
            let title = rules.nbt.text(e, &title)?;
            let description = e.read::<NetworkTag>()?;
            let description = rules.nbt.text(e, &description)?;
            stacks.count(title.saturating_add(description));
            rules.displayed_down(stacks, e)?;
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
        rules.down(stacks, e)?;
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
        rules.down(stacks, e)?;
    }
    rules.down(stacks, e)
}

pub fn merchant_offers(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    rebuilt: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    let offers = e.read::<VarInt>()?.value().0;
    for _ in 0..offers {
        cost(rules, stacks, e, rebuilt)?;
        rules.down(stacks, e)?;
        if *e.read::<u8>()?.value() != 0 {
            cost(rules, stacks, e, rebuilt)?;
        }
        e.bytes(MERCHANT_OFFER_TAIL)?;
    }
    Ok(())
}

fn cost(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    rebuilt: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let item = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    e.replace_var_int(&field, stacks.remaps().item.wire(item)?)?;
    e.read::<VarInt>()?;
    rules.required(stacks, e, rebuilt, item)
}

pub fn recipes(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let sets = e.read::<VarInt>()?.value().0;
    for _ in 0..sets {
        e.read::<&[u8]>()?;
        id_list(e, &stacks.remaps().item, rules.recipes.repeated)?;
    }
    let recipes = e.read::<VarInt>()?.value().0;
    for _ in 0..recipes {
        id_set(e, &stacks.remaps().item, rules.recipes.repeated)?;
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
                id_set(e, &stacks.remaps().item, rules.recipes.repeated)?;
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
        RecipeDisplayType::Smithing if rules.recipes.trim_pattern == TrimPattern::Template => {
            return smithing_display(rules, stacks, e);
        }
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

fn smithing_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let template = e.span(|e| (rules.slot_display)(rules, stacks, e, MAX_NESTING))?;
    for _ in 0..2 {
        (rules.slot_display)(rules, stacks, e, MAX_NESTING)?;
    }
    display(rules, stacks, e, MAX_NESTING, Some(template.bytes()))?;
    (rules.slot_display)(rules, stacks, e, MAX_NESTING)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEnd {
    Stays,
    Closes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HiddenWindows {
    windows: Vec<i32>,
}

impl HiddenWindows {
    pub fn clear(&mut self) {
        self.windows.clear();
    }

    pub fn hide(&mut self, window: i32) {
        if !self.windows.contains(&window) {
            self.windows.push(window);
        }
    }

    pub fn show(&mut self, window: i32) {
        self.windows.retain(|hidden| *hidden != window);
    }

    pub(crate) fn swallows(&mut self, body: &[u8], end: WindowEnd) -> Result<bool, TranslateError> {
        let window = VarInt::decode(&mut &*body).map_err(|_| MALFORMED)?.0;
        if !self.windows.contains(&window) {
            return Ok(false);
        }
        if end == WindowEnd::Closes {
            self.show(window);
        }
        Ok(true)
    }
}

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    Place, Refused, ValueRule, child_mut, filter_debug_stick, same_key,
};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_text::field_name::{COMPONENTS, ID, TYPE};

use crate::data::{BLOCK_RULES, HIDDEN_DEFAULTS, KEY_SUBSTITUTES, TRIM_INGREDIENTS};
use crate::text::take;
use crate::tooltip::{
    Display, FLAGGED, HIDE_ADDITIONAL_TOOLTIP, HIDE_TOOLTIP, HiddenDefault, HiddenValue, Modifier,
    Types,
};

const PAIR: Option<LayoutPair> = LayoutPair::above(PROTOCOL_1_21_4);
const REMOVAL: char = '!';
const SHOW_IN_TOOLTIP: &str = "show_in_tooltip";
const LEVELS: &str = "levels";
const MODIFIERS: &str = "modifiers";
const PREDICATES: &str = "predicates";
const RGB: &str = "rgb";
const SONG: &str = "song";
const TOOLTIP_HIDDEN: &str = "hide_tooltip";
const HIDDEN_COMPONENTS: &str = "hidden_components";
const SLOT: &str = "slot";
const STATE: &str = "state";
const SADDLE: &str = "saddle";
const CONTAINS: &str = "contains";
const COUNT: &str = "count";
const TEST: &str = "test";
const NBT: &str = "nbt";
const SHEARING_SOUND: &str = "shearing_sound";
const BODY: &str = "body";
const BREAKS_IN_CREATIVE: &str = "can_destroy_blocks_in_creative";
const EQUIPS_ON_INTERACTION: &str = "equip_on_interact";
const MATERIAL: &str = "material";
const PATTERN: &str = "pattern";
const ASSET_NAME: &str = "asset_name";
const ASSET_ID: &str = "asset_id";
pub(crate) const INGREDIENT: &str = "ingredient";
pub(crate) const TEMPLATE_ITEM: &str = "template_item";
const DEFAULT_INGREDIENT: &str = "minecraft:iron_ingot";
const DEFAULT_TEMPLATE: &str = "coast";
const TEMPLATE: &str = "_armor_trim_smithing_template";
const CREAKING_HEART: &str = "minecraft:creaking_heart";
const HEART_STATE: &str = "creaking_heart_state";
const ACTIVE: &str = "active";
const AWAKE: &str = "awake";
const UPROOTED: &str = "uprooted";

pub(crate) static CONVERSIONS: [ValueRule; 10] = [
    ValueRule {
        place: Place::Component(DataComponentType::AttributeModifiers),
        convert: modifiers,
    },
    ValueRule {
        place: Place::Component(DataComponentType::CanPlaceOn),
        convert: block_predicates,
    },
    ValueRule {
        place: Place::Component(DataComponentType::CanBreak),
        convert: block_predicates,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Trim),
        convert: trim,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Tool),
        convert: tool,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Equippable),
        convert: equippable,
    },
    ValueRule {
        place: Place::Component(DataComponentType::BlockState),
        convert: block_state,
    },
    ValueRule {
        place: Place::Component(DataComponentType::DebugStickState),
        convert: |hop, state| Ok(debug_stick(hop, state)),
    },
    ValueRule {
        place: Place::Predicate(DataComponentPredicateType::AttributeModifiers),
        convert: modifier_tests,
    },
    ValueRule {
        place: Place::Predicate(DataComponentPredicateType::CustomData),
        convert: |_, value| free(value).map(|()| 0),
    },
];

fn saddle_to_body(modifier: &mut NbtCompound) -> u64 {
    let Some(NbtTag::String(slot)) = child_mut(modifier, SLOT) else {
        return 0;
    };
    if slot != SADDLE {
        return 0;
    }
    *slot = BODY.to_owned();
    1
}

fn modifiers(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    let mut lost = 0u64;
    if hop == Direction::Down
        && let NbtTag::Compound(form) = value
        && let Some(modifiers) = child_mut(form, MODIFIERS)
    {
        listed(modifiers);
        for modifier in compounds(modifiers) {
            lost = lost.saturating_add(saddle_to_body(modifier));
        }
    }
    Ok(lost)
}

fn modifier_tests(hop: Direction, predicate: &mut NbtTag) -> Result<u64, Refused> {
    let mut lost = 0u64;
    if hop == Direction::Down
        && let NbtTag::Compound(predicate) = predicate
        && let Some(NbtTag::Compound(collection)) = child_mut(predicate, MODIFIERS)
    {
        for (name, tests) in &mut collection.child_tags {
            for element in compounds(tests) {
                let test = match name.as_str() {
                    CONTAINS => Some(element),
                    COUNT => match child_mut(element, TEST) {
                        Some(NbtTag::Compound(test)) => Some(test),
                        _ => None,
                    },
                    _ => None,
                };
                lost = lost.saturating_add(test.map_or(0, saddle_to_body));
            }
        }
    }
    Ok(lost)
}

fn block_predicates(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    let predicates = match (hop, value) {
        (Direction::Down, NbtTag::Compound(form)) => child_mut(form, PREDICATES),
        (Direction::Down, _) => None,
        (Direction::Up, value) => Some(value),
    };
    let Some(predicates) = predicates else {
        return Ok(0);
    };
    if hop == Direction::Down {
        listed(predicates);
    }
    let mut lost = 0usize;
    for predicate in compounds(predicates) {
        if hop == Direction::Down {
            for name in [COMPONENTS, PREDICATES] {
                lost = lost.saturating_add(match take(predicate, name) {
                    Some(NbtTag::Compound(tests)) => tests.child_tags.len(),
                    Some(NbtTag::List(tests)) => tests.len(),
                    _ => 0,
                });
            }
        }
        if let Some(state) = child_mut(predicate, STATE) {
            rename_state(hop, state);
        }
        if let Some(nbt) = child_mut(predicate, NBT) {
            free(nbt)?;
        }
    }
    Ok(u64::try_from(lost).unwrap_or(u64::MAX))
}

fn free(value: &mut NbtTag) -> Result<(), Refused> {
    if let NbtTag::String(text) = value {
        *value = NbtTag::Compound(parse_compound(text).map_err(|_| Refused)?);
    }
    match value {
        NbtTag::Compound(_) => Ok(()),
        _ => Err(Refused),
    }
}

fn trim(hop: Direction, trim: &mut NbtTag) -> Result<u64, Refused> {
    let NbtTag::Compound(trim) = trim else {
        return Ok(0);
    };
    if hop == Direction::Up {
        for (part, field) in [(MATERIAL, INGREDIENT), (PATTERN, TEMPLATE_ITEM)] {
            if let Some(direct) = child_mut(trim, part) {
                remove_field(direct, field);
            }
        }
        return Ok(0);
    }
    if let Some(NbtTag::Compound(material)) = child_mut(trim, MATERIAL)
        && let Some(item) = material.get_string(ASSET_NAME).map(ingredient)
    {
        material.put(INGREDIENT, item);
    }
    if let Some(NbtTag::Compound(pattern)) = child_mut(trim, PATTERN)
        && let Some(item) = pattern
            .get_string(ASSET_ID)
            .and_then(|asset| PAIR.and_then(|pair| template(pair.older, asset)))
    {
        pattern.put(TEMPLATE_ITEM, item);
    }
    Ok(0)
}

fn tool(hop: Direction, tool: &mut NbtTag) -> Result<u64, Refused> {
    if hop == Direction::Down {
        remove_field(tool, BREAKS_IN_CREATIVE);
    }
    Ok(0)
}

fn equippable(hop: Direction, equippable: &mut NbtTag) -> Result<u64, Refused> {
    if let NbtTag::Compound(equippable) = equippable
        && hop == Direction::Down
    {
        if equippable.get_string(SLOT) == Some(SADDLE) {
            return Err(Refused);
        }
        take(equippable, EQUIPS_ON_INTERACTION);
        take(equippable, SHEARING_SOUND);
    }
    Ok(0)
}

fn block_state(hop: Direction, state: &mut NbtTag) -> Result<u64, Refused> {
    rename_state(hop, state);
    Ok(0)
}

fn rename_state(hop: Direction, state: &mut NbtTag) {
    let NbtTag::Compound(state) = state else {
        return;
    };
    for (name, value) in &mut state.child_tags {
        if let NbtTag::String(text) = value
            && let Some(heart) = property(hop, name, text)
        {
            *name = heart.name.to_string();
            *text = heart.value.to_string();
        }
    }
}

pub(crate) fn tooltip(hop: Direction, item: Option<&str>, components: &mut NbtCompound) -> u64 {
    let Some(pair) = PAIR else {
        return 0;
    };
    match hop {
        Direction::Down => tooltip_down(pair, item, components),
        Direction::Up => {
            tooltip_up(pair.newer, components);
            0
        }
    }
}

fn tooltip_down(pair: LayoutPair, item: Option<&str>, components: &mut NbtCompound) -> u64 {
    let LayoutPair { older, newer } = pair;
    let mut display = Display::default();
    components.child_tags.retain(|(name, value)| {
        let key = Key::of(name);
        if DataComponentType::read(key.name) != Some(DataComponentType::TooltipDisplay) {
            return true;
        }
        if !key.removal {
            display = display_of(newer, value);
        }
        false
    });
    let mut mentioned = Types::default();
    for (name, value) in &mut components.child_tags {
        let key = Key::of(name);
        let Some(component) = DataComponentType::read(key.name)
            .filter(|component| number_of(older, *component).is_some())
        else {
            continue;
        };
        let id = number_of(newer, component);
        if let Some(id) = id {
            mentioned.insert(id);
        }
        if key.removal {
            continue;
        }
        if let Some(name) = wrapper(component) {
            wrap(value, name);
        }
        let hidden =
            FLAGGED.contains(&component) && id.is_some_and(|id| display.hidden.contains(id));
        if let (true, NbtTag::Compound(form)) = (hidden, value) {
            form.put_false(SHOW_IN_TOOLTIP);
        }
    }
    let item = item.and_then(|item| item_id(older, item));
    hide(pair, components, display, mentioned, item)
}

fn hide(
    LayoutPair { older, newer }: LayoutPair,
    components: &mut NbtCompound,
    display: Display,
    mentioned: Types,
    item: Option<u32>,
) -> u64 {
    let additional = Types::additional(newer);
    for (name, hides) in [
        (HIDE_TOOLTIP, display.hides_all),
        (HIDE_ADDITIONAL_TOOLTIP, display.hidden.meets(additional)),
    ] {
        if hides {
            components.put(name, NbtCompound::new());
        }
    }
    let mut flagged = Types::default();
    for component in FLAGGED {
        let Some(id) = number_of(newer, component) else {
            continue;
        };
        flagged.insert(id);
        if display.hidden.contains(id)
            && !mentioned.contains(id)
            && let Some(default) =
                item.and_then(|item| HiddenDefault::value_of(&HIDDEN_DEFAULTS, item, component))
        {
            components.put(component.as_static_str(), hidden_value(default));
        }
    }
    let unmapped = display
        .hidden
        .without(additional)
        .without(flagged)
        .iter()
        .filter_map(|id| newer.component_type(id))
        .filter(|component| number_of(older, *component).is_some())
        .count();
    u64::try_from(unmapped).unwrap_or(u64::MAX)
}

fn tooltip_up(newer: &Layouts, components: &mut NbtCompound) {
    let mut display = Display::default();
    components.child_tags.retain_mut(|(name, value)| {
        let key = Key::of(name);
        if same_key(HIDE_TOOLTIP, key.name) {
            display.hides_all |= !key.removal;
            return false;
        }
        if same_key(HIDE_ADDITIONAL_TOOLTIP, key.name) {
            if !key.removal {
                display.hidden = display.hidden.with(Types::additional(newer));
            }
            return false;
        }
        let Some((component, id)) = DataComponentType::read(key.name)
            .filter(|_| !key.removal)
            .and_then(|component| Some((component, number_of(newer, component)?)))
        else {
            return true;
        };
        if FLAGGED.contains(&component)
            && let NbtTag::Compound(form) = value
            && take(form, SHOW_IN_TOOLTIP).is_some_and(|flag| !is_true(&flag))
        {
            display.hidden.insert(id);
        }
        if let Some(name) = wrapper(component) {
            unwrap(value, name);
        }
        true
    });
    if display.hides_all || !display.hidden.is_empty() {
        let hidden = display
            .hidden
            .iter()
            .filter_map(|id| newer.data_component_types.name(id))
            .map(NbtTag::from)
            .collect::<Vec<_>>();
        let mut form = NbtCompound::new();
        form.put_bool(TOOLTIP_HIDDEN, display.hides_all);
        form.put_list(HIDDEN_COMPONENTS, hidden);
        components.put(DataComponentType::TooltipDisplay.as_static_str(), form);
    }
}

struct Key<'n> {
    removal: bool,
    name: &'n str,
}

impl<'n> Key<'n> {
    fn of(name: &'n str) -> Self {
        match name.strip_prefix(REMOVAL) {
            Some(name) => Self {
                removal: true,
                name,
            },
            None => Self {
                removal: false,
                name,
            },
        }
    }
}

fn display_of(newer: &Layouts, value: &NbtTag) -> Display {
    let NbtTag::Compound(value) = value else {
        return Display::default();
    };
    let mut hidden = Types::default();
    for name in value.get_list(HIDDEN_COMPONENTS).unwrap_or_default() {
        if let NbtTag::String(name) = name
            && let Some(component) = DataComponentType::read(name)
            && let Some(id) = number_of(newer, component)
        {
            hidden.insert(id);
        }
    }
    Display {
        hides_all: value.get(TOOLTIP_HIDDEN).is_some_and(is_true),
        hidden,
    }
}

fn number_of(layouts: &Layouts, component: DataComponentType) -> Option<u32> {
    layouts.data_component_types.id(component)
}

pub(crate) fn item_id(layouts: &Layouts, item: &str) -> Option<u32> {
    let item = ResourceLocation::read(item).ok()?;
    layouts.items?.id_of(item)
}

fn is_true(tag: &NbtTag) -> bool {
    !matches!(tag, NbtTag::Byte(0))
}

fn wrapper(component: DataComponentType) -> Option<&'static str> {
    Some(match component {
        DataComponentType::Enchantments | DataComponentType::StoredEnchantments => LEVELS,
        DataComponentType::AttributeModifiers => MODIFIERS,
        DataComponentType::CanPlaceOn | DataComponentType::CanBreak => PREDICATES,
        DataComponentType::DyedColor => RGB,
        DataComponentType::JukeboxPlayable => SONG,
        _ => return None,
    })
}

fn wrap(value: &mut NbtTag, name: &str) {
    let mut form = NbtCompound::new();
    form.put(name, core::mem::replace(value, NbtTag::End));
    *value = NbtTag::Compound(form);
}

fn unwrap(value: &mut NbtTag, name: &str) {
    if let NbtTag::Compound(form) = value
        && let Some(inner) = take(form, name)
    {
        *value = inner;
    }
}

fn listed(value: &mut NbtTag) {
    if !matches!(value, NbtTag::List(_)) {
        *value = NbtTag::List(vec![core::mem::replace(value, NbtTag::End)]);
    }
}

fn compounds(value: &mut NbtTag) -> impl Iterator<Item = &mut NbtCompound> {
    let tags = match value {
        NbtTag::List(tags) => tags.as_mut_slice(),
        tag => core::slice::from_mut(tag),
    };
    tags.iter_mut().filter_map(|tag| match tag {
        NbtTag::Compound(compound) => Some(compound),
        _ => None,
    })
}

fn remove_field(value: &mut NbtTag, name: &str) {
    if let NbtTag::Compound(value) = value {
        take(value, name);
    }
}

fn hidden_value(default: &HiddenValue) -> NbtCompound {
    let mut form = NbtCompound::new();
    match default {
        HiddenValue::Modifiers(modifiers) => {
            form.put_list(MODIFIERS, modifiers.iter().map(modifier).collect());
        }
        HiddenValue::Song(song) => form.put(SONG, *song),
    }
    form.put_false(SHOW_IN_TOOLTIP);
    form
}

fn modifier(modifier: &Modifier) -> NbtTag {
    let string = |text: &str| NbtTag::String(String::from(text));
    NbtTag::Compound(
        [
            (TYPE, string(modifier.attribute)),
            (ID, string(modifier.id)),
            ("amount", NbtTag::Double(modifier.amount)),
            ("operation", string(modifier.operation)),
            (SLOT, string(modifier.slot)),
        ]
        .map(|(name, value)| (name.to_string(), value))
        .into_iter()
        .collect(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Property {
    pub(crate) name: &'static str,
    pub(crate) value: &'static str,
}

fn renamed(direction: Direction, name: &str) -> Option<&'static str> {
    match direction {
        Direction::Down if name == HEART_STATE => Some(ACTIVE),
        Direction::Up if name == ACTIVE => Some(HEART_STATE),
        _ => None,
    }
}

pub(crate) fn property(direction: Direction, name: &str, value: &str) -> Option<Property> {
    let name = renamed(direction, name)?;
    let value = match direction {
        Direction::Down if value == AWAKE => "true",
        Direction::Down => "false",
        Direction::Up if value == "true" => AWAKE,
        Direction::Up => UPROOTED,
    };
    Some(Property { name, value })
}

pub(crate) fn debug_stick(direction: Direction, state: &mut NbtTag) -> u64 {
    filter_debug_stick(
        &KEY_SUBSTITUTES,
        &BLOCK_RULES,
        direction,
        state,
        |block, property| {
            if same_key(block, CREAKING_HEART)
                && let NbtTag::String(property) = property
                && let Some(name) = renamed(direction, property)
            {
                *property = name.to_string();
            }
        },
    )
}

fn path(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, path)| path)
}

pub(crate) fn ingredient(material: &str) -> &'static str {
    TRIM_INGREDIENTS
        .iter()
        .find(|(known, _)| path(known) == path(material))
        .map_or(DEFAULT_INGREDIENT, |(_, item)| *item)
}

pub(crate) fn template(older: &Layouts, pattern: &str) -> Option<&'static str> {
    let named = |pattern: &str| {
        older.items?.names().iter().copied().find(|item| {
            path(item)
                .strip_suffix(TEMPLATE)
                .is_some_and(|known| known == pattern)
        })
    };
    named(path(pattern)).or_else(|| named(DEFAULT_TEMPLATE))
}

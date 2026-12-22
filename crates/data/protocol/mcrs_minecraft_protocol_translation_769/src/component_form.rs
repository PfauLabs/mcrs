use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::{LayoutPair, Layouts};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{child_mut, same_key};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID, TYPE};

use crate::data::{HIDDEN_DEFAULTS, KEY_SUBSTITUTES};
use crate::text::take;
use crate::tooltip::{
    Display, FLAGGED, HIDE_ADDITIONAL_TOOLTIP, HIDE_TOOLTIP, HiddenDefault, HiddenValue, Modifier,
    Types,
};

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
const ITEM: &str = "item";
const STATE: &str = "state";
const SADDLE: &str = "saddle";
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
const INGREDIENTS: [(&str, &str); 11] = [
    ("amethyst", "minecraft:amethyst_shard"),
    ("copper", "minecraft:copper_ingot"),
    ("diamond", "minecraft:diamond"),
    ("emerald", "minecraft:emerald"),
    ("gold", "minecraft:gold_ingot"),
    ("iron", "minecraft:iron_ingot"),
    ("lapis", "minecraft:lapis_lazuli"),
    ("netherite", "minecraft:netherite_ingot"),
    ("quartz", "minecraft:quartz"),
    ("redstone", "minecraft:redstone"),
    ("resin", "minecraft:resin_brick"),
];
const BLOCK: &str = "minecraft:block";
const CREAKING_HEART: &str = "minecraft:creaking_heart";
const HEART_STATE: &str = "creaking_heart_state";
const ACTIVE: &str = "active";
const AWAKE: &str = "awake";
const UPROOTED: &str = "uprooted";

pub(crate) fn stack(pair: LayoutPair, direction: Direction, stack: &mut NbtCompound) -> u64 {
    let mut forms = Forms::new(pair, direction);
    forms.stack(stack);
    forms.lost
}

pub(crate) fn lock(pair: LayoutPair, direction: Direction, lock: &mut NbtTag) -> u64 {
    let mut forms = Forms::new(pair, direction);
    forms.lock(lock);
    forms.lost
}

struct Forms {
    pair: LayoutPair,
    direction: Direction,
    lost: u64,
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

fn number_of(layouts: &Layouts, component: DataComponentType) -> Option<u32> {
    layouts.data_component_types?.id(component)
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

impl Forms {
    fn new(pair: LayoutPair, direction: Direction) -> Self {
        Self {
            pair,
            direction,
            lost: 0,
        }
    }

    fn lose(&mut self, count: usize) {
        self.lost = self
            .lost
            .saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
    }

    fn stack(&mut self, stack: &mut NbtCompound) {
        let item = stack
            .get_string(ID)
            .and_then(|item| self.pair.older.items?.id_of(item));
        if let Some(NbtTag::Compound(components)) = child_mut(stack, COMPONENTS) {
            self.components(components, item);
        }
    }

    fn lock(&mut self, lock: &mut NbtTag) {
        if let NbtTag::Compound(predicate) = lock
            && let Some(NbtTag::Compound(components)) = child_mut(predicate, COMPONENTS)
        {
            self.components(components, None);
        }
    }

    fn components(&mut self, components: &mut NbtCompound, item: Option<u32>) {
        match self.direction {
            Direction::Down => self.components_down(components, item),
            Direction::Up => self.components_up(components),
        }
    }

    fn components_down(&mut self, components: &mut NbtCompound, item: Option<u32>) {
        let LayoutPair { older, newer } = self.pair;
        let mut display = Display::default();
        let mut mentioned = Types::default();
        components.child_tags.retain_mut(|(name, value)| {
            let key = Key::of(name);
            let component = DataComponentType::read(key.name);
            if component == Some(DataComponentType::TooltipDisplay) {
                if !key.removal {
                    display = self.display(value);
                }
                return false;
            }
            let shared = component.filter(|component| number_of(older, *component).is_some());
            let Some(component) = shared else {
                self.lose(usize::from(!key.removal));
                return false;
            };
            if let Some(id) = number_of(newer, component) {
                mentioned.insert(id);
            }
            key.removal || self.value_down(component, value)
        });
        for (name, value) in &mut components.child_tags {
            let hidden = DataComponentType::read(name)
                .filter(|component| FLAGGED.contains(component))
                .and_then(|component| number_of(newer, component))
                .is_some_and(|id| display.hidden.contains(id));
            if let (true, NbtTag::Compound(form)) = (hidden, value) {
                form.put_false(SHOW_IN_TOOLTIP);
            }
        }
        self.hide(components, display, mentioned, item);
    }

    fn display(&self, value: &NbtTag) -> Display {
        let NbtTag::Compound(value) = value else {
            return Display::default();
        };
        let mut hidden = Types::default();
        for name in value.get_list(HIDDEN_COMPONENTS).unwrap_or_default() {
            if let NbtTag::String(name) = name
                && let Some(component) = DataComponentType::read(name)
                && let Some(id) = number_of(self.pair.newer, component)
            {
                hidden.insert(id);
            }
        }
        Display {
            hides_all: value.get(TOOLTIP_HIDDEN).is_some_and(is_true),
            hidden,
        }
    }

    fn hide(
        &mut self,
        components: &mut NbtCompound,
        display: Display,
        mentioned: Types,
        item: Option<u32>,
    ) {
        let LayoutPair { older, newer } = self.pair;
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
        self.lose(unmapped);
    }

    fn value_down(&mut self, component: DataComponentType, value: &mut NbtTag) -> bool {
        match component {
            DataComponentType::AttributeModifiers => {
                listed(value);
                for modifier in compounds(value) {
                    if let Some(NbtTag::String(slot)) = child_mut(modifier, SLOT)
                        && slot == SADDLE
                    {
                        *slot = BODY.to_owned();
                        self.lose(1);
                    }
                }
            }
            DataComponentType::CanPlaceOn | DataComponentType::CanBreak => {
                listed(value);
                self.predicates_down(value);
            }
            DataComponentType::Trim => self.trim_down(value),
            DataComponentType::Tool => remove_field(value, BREAKS_IN_CREATIVE),
            DataComponentType::Equippable => {
                if let NbtTag::Compound(value) = value
                    && value.get_string(SLOT) == Some(SADDLE)
                {
                    self.lose(1);
                    return false;
                }
                remove_field(value, EQUIPS_ON_INTERACTION);
            }
            _ => self.shared_value(component, value),
        }
        if let Some(name) = wrapper(component) {
            wrap(value, name);
        }
        true
    }

    fn predicates_down(&mut self, predicates: &mut NbtTag) {
        for predicate in compounds(predicates) {
            for name in [COMPONENTS, PREDICATES] {
                match take(predicate, name) {
                    Some(NbtTag::Compound(tests)) => self.lose(tests.child_tags.len()),
                    Some(NbtTag::List(tests)) => self.lose(tests.len()),
                    _ => {}
                }
            }
            if let Some(state) = child_mut(predicate, STATE) {
                self.state(state);
            }
        }
    }

    fn trim_down(&self, trim: &mut NbtTag) {
        let NbtTag::Compound(trim) = trim else {
            return;
        };
        if let Some(NbtTag::Compound(material)) = child_mut(trim, MATERIAL)
            && let Some(item) = material.get_string(ASSET_NAME).map(ingredient)
        {
            material.put(INGREDIENT, item);
        }
        if let Some(NbtTag::Compound(pattern)) = child_mut(trim, PATTERN)
            && let Some(item) = pattern
                .get_string(ASSET_ID)
                .and_then(|asset| template(self.pair.older, asset))
        {
            pattern.put(TEMPLATE_ITEM, item);
        }
    }

    fn shared_value(&mut self, component: DataComponentType, value: &mut NbtTag) {
        match component {
            DataComponentType::BlockState => self.state(value),
            DataComponentType::DebugStickState => {
                self.lost = self.lost.saturating_add(debug_stick(self.direction, value));
            }
            DataComponentType::Container => {
                for slot in compounds(value) {
                    if let Some(NbtTag::Compound(stack)) = child_mut(slot, ITEM) {
                        self.stack(stack);
                    }
                }
            }
            DataComponentType::BundleContents
            | DataComponentType::ChargedProjectiles
            | DataComponentType::UseRemainder => {
                compounds(value).for_each(|stack| self.stack(stack));
            }
            DataComponentType::Lock => self.lock(value),
            _ => {}
        }
    }

    fn state(&self, state: &mut NbtTag) {
        let NbtTag::Compound(state) = state else {
            return;
        };
        for (name, value) in &mut state.child_tags {
            if let NbtTag::String(text) = value
                && let Some(heart) = property(self.direction, name, text)
            {
                *name = heart.name.to_string();
                *text = heart.value.to_string();
            }
        }
    }

    fn components_up(&mut self, components: &mut NbtCompound) {
        let newer = self.pair.newer;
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
            let component = DataComponentType::read(key.name);
            let Some((component, id)) =
                component.and_then(|component| Some((component, number_of(newer, component)?)))
            else {
                self.lose(usize::from(!key.removal));
                return false;
            };
            if !key.removal && self.value_up(component, value) == Shown::No {
                display.hidden.insert(id);
            }
            true
        });
        if display.hides_all || !display.hidden.is_empty() {
            let hidden = display
                .hidden
                .iter()
                .filter_map(|id| newer.data_component_types?.name(id))
                .map(NbtTag::from)
                .collect::<Vec<_>>();
            let mut form = NbtCompound::new();
            form.put_bool(TOOLTIP_HIDDEN, display.hides_all);
            form.put_list(HIDDEN_COMPONENTS, hidden);
            components.put(DataComponentType::TooltipDisplay.as_static_str(), form);
        }
    }

    fn value_up(&mut self, component: DataComponentType, value: &mut NbtTag) -> Shown {
        let mut shown = Shown::Yes;
        if FLAGGED.contains(&component)
            && let NbtTag::Compound(form) = value
            && take(form, SHOW_IN_TOOLTIP).is_some_and(|flag| !is_true(&flag))
        {
            shown = Shown::No;
        }
        if let Some(name) = wrapper(component) {
            unwrap(value, name);
        }
        match component {
            DataComponentType::CanPlaceOn | DataComponentType::CanBreak => {
                for predicate in compounds(value) {
                    if let Some(state) = child_mut(predicate, STATE) {
                        self.state(state);
                    }
                }
            }
            DataComponentType::Trim => {
                if let NbtTag::Compound(trim) = value {
                    for (part, field) in [(MATERIAL, INGREDIENT), (PATTERN, TEMPLATE_ITEM)] {
                        if let Some(direct) = child_mut(trim, part) {
                            remove_field(direct, field);
                        }
                    }
                }
            }
            _ => self.shared_value(component, value),
        }
        shown
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Yes,
    No,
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
    let NbtTag::Compound(state) = state else {
        return 0;
    };
    let before = state.child_tags.len();
    if direction == Direction::Down {
        state
            .child_tags
            .retain(|(block, _)| !source_only_block(block));
    }
    for (block, property) in &mut state.child_tags {
        if same_key(block, CREAKING_HEART)
            && let NbtTag::String(property) = property
            && let Some(name) = renamed(direction, property)
        {
            *property = name.to_string();
        }
    }
    u64::try_from(before.saturating_sub(state.child_tags.len())).unwrap_or(u64::MAX)
}

fn source_only_block(block: &str) -> bool {
    KEY_SUBSTITUTES
        .iter()
        .any(|row| row.registry == BLOCK && row.key != row.substitute && same_key(row.key, block))
}

fn path(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, path)| path)
}

pub(crate) fn ingredient(material: &str) -> &'static str {
    INGREDIENTS
        .iter()
        .find(|(known, _)| *known == path(material))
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

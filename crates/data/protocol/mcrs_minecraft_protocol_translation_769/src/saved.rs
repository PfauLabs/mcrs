use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema};
use mcrs_minecraft_protocol_translation_rules::{
    KeyWalk, ListSounds, NbtConversion, NbtRules, ObjectContent, Place, Side, SoundIdKey,
    SoundRule, Step, TextForm, apply_block_rules, child_mut, substitute_key,
};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::component_form;
use crate::data::{BLOCK_RULES, KEY_RENAMES, KEY_SUBSTITUTES};
use crate::text::{self, take};

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_4);
const PAIR: Option<LayoutPair> = LayoutPair::above(PROTOCOL_1_21_4);
const TEXTS: [&str; 4] = ["description", "title", "author", "style"];
const PREDICATES: &str = "predicates";
const SHEARING_SOUND: &str = "shearing_sound";
const COUNT: &str = "count";
const TEXT_COMPONENTS: [DataComponentType; 4] = [
    DataComponentType::CustomName,
    DataComponentType::ItemName,
    DataComponentType::Lore,
    DataComponentType::WrittenBookContent,
];

static WALK: KeyWalk<()> = KeyWalk::flat(
    |(), key| substitute_key(&KEY_SUBSTITUTES, key),
    SoundRule::of(OLDER, 0, ListSounds::PerString, SoundIdKey::Substitute),
);

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: PAIR,
    down_source: Side::Newer,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Json {
        components: &TEXT_COMPONENTS,
        read_json: text::from_json,
        read_nbt: text_up,
    },
    finish: Some(component_form::finish),
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: Some(text::events_down),
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &KEY_RENAMES,
    reads: |_, _| false,
};

static CONVERSIONS: [NbtConversion; 1] = [NbtConversion {
    place: Place::Component(DataComponentType::Equippable),
    convert: shearing_sound,
}];

fn shearing_sound(hop: Direction, equippable: &mut NbtTag) -> Step {
    let NbtTag::Compound(equippable) = equippable else {
        return Step::Kept;
    };
    let sent = equippable.child_tags.len();
    if hop == Direction::Down {
        equippable
            .child_tags
            .retain(|(key, _)| key != SHEARING_SOUND);
    }
    if equippable.child_tags.len() == sent {
        Step::Kept
    } else {
        Step::Changed { lost: 0 }
    }
}

pub(crate) fn text_up(text: &mut NbtTag) -> u64 {
    text::up(text, item_up)
}

pub(crate) fn json(text: &mut NbtTag) -> u64 {
    match HOVERS.json(text) {
        Some(lost) => lost,
        None => 1,
    }
}

fn item_up(item: &mut NbtCompound) -> Step {
    let tests = lock_of(item).and_then(take_tests);
    let step = HOVERS.stack(Direction::Up, item);
    if let (Some(tests), Some(lock)) = (tests, lock_of(item)) {
        put_tests(lock, tests);
    }
    step
}

fn lock_of(item: &mut NbtCompound) -> Option<&mut NbtTag> {
    match child_mut(item, COMPONENTS)? {
        NbtTag::Compound(components) => {
            child_mut(components, DataComponentType::Lock.as_static_str())
        }
        _ => None,
    }
}

fn take_tests(lock: &mut NbtTag) -> Option<(usize, NbtTag)> {
    let NbtTag::Compound(predicate) = lock else {
        return None;
    };
    let at = predicate
        .child_tags
        .iter()
        .position(|(name, _)| name == PREDICATES);
    at.zip(take(predicate, PREDICATES))
}

fn put_tests(lock: &mut NbtTag, (at, tests): (usize, NbtTag)) {
    let NbtTag::Compound(predicate) = lock else {
        return;
    };
    let mut walked = core::mem::take(&mut predicate.child_tags).into_iter();
    let fields = &mut predicate.child_tags;
    fields.extend(walked.by_ref().take(at));
    fields.push((PREDICATES.to_string(), tests));
    fields.extend(walked);
}

pub(crate) fn lock_up(lock: &mut NbtTag) -> Option<u64> {
    let tests = take_tests(lock);
    let lost = HOVERS.lock(Direction::Up, lock)?;
    if let Some(tests) = tests {
        put_tests(lock, tests);
    }
    Some(lost)
}

pub(crate) fn compound(compound: &mut NbtCompound) -> u64 {
    if is_stack(compound) {
        return stack(compound);
    }
    apply_block_rules(compound, &BLOCK_RULES);
    let mut lost = 0u64;
    for (name, child) in &mut compound.child_tags {
        lost = lost.saturating_add(match name.as_str() {
            name if TEXTS.contains(&name) => HOVERS.tree(child),
            name => WALK.child(name, child, &mut self::compound),
        });
    }
    lost
}

fn is_stack(compound: &NbtCompound) -> bool {
    let counted = matches!(
        compound.get(COUNT),
        Some(NbtTag::Byte(_) | NbtTag::Short(_) | NbtTag::Int(_) | NbtTag::Long(_))
    );
    let patched = matches!(compound.get(COMPONENTS), Some(NbtTag::Compound(_)));
    (counted || patched)
        && PAIR.is_some_and(|pair| {
            compound
                .get_string(ID)
                .is_some_and(|item| component_form::item_id(pair.newer, item).is_some())
        })
}

pub(crate) fn stack(stack: &mut NbtCompound) -> u64 {
    let source = stack.clone();
    match HOVERS.stack(Direction::Down, stack) {
        Step::Kept => 0,
        Step::Changed { lost } => lost,
        Step::Removed => {
            *stack = source;
            stack.child_tags.retain(|(name, _)| name != COMPONENTS);
            1
        }
    }
}

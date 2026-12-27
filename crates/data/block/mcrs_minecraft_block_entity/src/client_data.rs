use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_resource::ResourceLocation;

use crate::SignText;
use crate::client_form::Form;

#[derive(Clone, Copy)]
enum Fill {
    Str(&'static str),
    Byte(i8),
    Short(i16),
    ShortOfInt(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Compound,
    List,
    SignText,
    Air,
    InstanceData,
}

#[derive(Clone, Copy)]
enum Rule {
    Saved,
    SavedTrue,
    Always(Fill),
    Unread(Fill),
    Clamped { min: i32, max: i32, default: i32 },
    OneOf(Choices),
    Location,
    Joint,
    Active(Fill),
    HitDirection,
}

#[derive(Clone, Copy)]
struct Choices {
    default: &'static str,
    others: &'static [&'static str],
}

impl Choices {
    fn contains(self, text: &str) -> bool {
        self.default == text || self.others.contains(&text)
    }
}

#[derive(Clone, Copy)]
struct Key {
    name: &'static str,
    rule: Rule,
    form: Form,
}

#[derive(Clone, Copy)]
struct Row {
    sent: &'static [Key],
}

const fn key(name: &'static str, rule: Rule) -> Key {
    Key {
        name,
        rule,
        form: Form::Scalar,
    }
}

impl Key {
    const fn holding(self, form: Form) -> Key {
        Key { form, ..self }
    }
}

const fn saved(name: &'static str) -> Key {
    key(name, Rule::Saved)
}

const fn saved_true(name: &'static str) -> Key {
    key(name, Rule::SavedTrue)
}

const fn always(name: &'static str, fill: Fill) -> Key {
    key(name, Rule::Always(fill))
}

const fn clamped(name: &'static str, min: i32, max: i32, default: i32) -> Key {
    key(name, Rule::Clamped { min, max, default })
}

const fn one_of(name: &'static str, choices: Choices) -> Key {
    key(name, Rule::OneOf(choices))
}

const fn row(sent: &'static [Key]) -> Row {
    Row { sent }
}

const NONE: Row = row(&[]);

const ROTATIONS: Choices = Choices {
    default: "NONE",
    others: &["CLOCKWISE_90", "CLOCKWISE_180", "COUNTERCLOCKWISE_90"],
};
const MIRRORS: Choices = Choices {
    default: "NONE",
    others: &["LEFT_RIGHT", "FRONT_BACK"],
};
const STRUCTURE_MODES: Choices = Choices {
    default: "DATA",
    others: &["SAVE", "LOAD", "CORNER"],
};

const SIGN: Row = row(&[
    always("front_text", Fill::SignText).holding(Form::Side),
    always("back_text", Fill::SignText).holding(Form::Side),
    always("is_waxed", Fill::Byte(0)),
    saved_true("allow_op_features"),
]);

const ROWS: &[(BlockEntityType, Row)] = &[
    (BlockEntityType::Sign, SIGN),
    (BlockEntityType::HangingSign, SIGN),
    (
        BlockEntityType::MobSpawner,
        row(&[
            always("Delay", Fill::Short(20)),
            always("MinSpawnDelay", Fill::ShortOfInt(200)),
            always("MaxSpawnDelay", Fill::ShortOfInt(800)),
            always("SpawnCount", Fill::ShortOfInt(4)),
            always("MaxNearbyEntities", Fill::ShortOfInt(6)),
            always("RequiredPlayerRange", Fill::ShortOfInt(16)),
            always("SpawnRange", Fill::ShortOfInt(4)),
            saved("SpawnData").holding(Form::SpawnData),
        ]),
    ),
    (
        BlockEntityType::CreakingHeart,
        row(&[saved("creaking").holding(Form::Ints(4))]),
    ),
    (
        BlockEntityType::Piston,
        row(&[
            always("blockState", Fill::Air).holding(Form::BlockState),
            always("facing", Fill::Byte(0)),
            always("progress", Fill::Float(0.0)),
            always("extending", Fill::Byte(0)),
            always("source", Fill::Byte(0)),
        ]),
    ),
    (
        BlockEntityType::Beacon,
        row(&[
            key("Levels", Rule::Unread(Fill::Int(0))),
            saved("primary_effect").holding(Form::Location),
            saved("secondary_effect").holding(Form::Location),
            saved("CustomName").holding(Form::Text),
        ]),
    ),
    (
        BlockEntityType::Skull,
        row(&[
            saved("profile").holding(Form::Profile),
            saved("note_block_sound").holding(Form::Location),
            saved("custom_name").holding(Form::Text),
        ]),
    ),
    (
        BlockEntityType::Banner,
        row(&[
            always("components", Fill::Compound).holding(Form::Components),
            saved("patterns").holding(Form::Patterns),
            saved("CustomName").holding(Form::Text),
        ]),
    ),
    (
        BlockEntityType::StructureBlock,
        row(&[
            key("name", Rule::Location),
            always("author", Fill::Str("")),
            always("metadata", Fill::Str("")),
            clamped("posX", -48, 48, 0),
            clamped("posY", -48, 48, 1),
            clamped("posZ", -48, 48, 0),
            clamped("sizeX", 0, 48, 0),
            clamped("sizeY", 0, 48, 0),
            clamped("sizeZ", 0, 48, 0),
            one_of("rotation", ROTATIONS),
            one_of("mirror", MIRRORS),
            one_of("mode", STRUCTURE_MODES),
            always("ignoreEntities", Fill::Byte(1)),
            always("strict", Fill::Byte(0)),
            always("powered", Fill::Byte(0)),
            always("showair", Fill::Byte(0)),
            always("showboundingbox", Fill::Byte(1)),
            always("integrity", Fill::Float(1.0)),
            always("seed", Fill::Long(0)),
        ]),
    ),
    (
        BlockEntityType::EndGateway,
        row(&[
            always("Age", Fill::Long(0)),
            saved("exit_portal").holding(Form::Ints(3)),
            saved_true("ExactTeleport"),
        ]),
    ),
    (
        BlockEntityType::Conduit,
        row(&[saved("Target").holding(Form::Ints(4))]),
    ),
    (
        BlockEntityType::Jigsaw,
        row(&[
            always("name", Fill::Str("minecraft:empty")).holding(Form::Location),
            always("target", Fill::Str("minecraft:empty")).holding(Form::Location),
            always("pool", Fill::Str("minecraft:empty")).holding(Form::Location),
            always("final_state", Fill::Str("minecraft:air")),
            key("joint", Rule::Joint),
            always("placement_priority", Fill::Int(0)),
            always("selection_priority", Fill::Int(0)),
        ]),
    ),
    (
        BlockEntityType::Campfire,
        row(&[always("Items", Fill::List).holding(Form::Stacks)]),
    ),
    (
        BlockEntityType::Shelf,
        row(&[
            always("Items", Fill::List).holding(Form::Stacks),
            always("align_items_to_bottom", Fill::Byte(0)),
        ]),
    ),
    (
        BlockEntityType::BrushableBlock,
        row(&[
            key("hit_direction", Rule::HitDirection),
            saved("item").holding(Form::Stack),
        ]),
    ),
    (
        BlockEntityType::DecoratedPot,
        row(&[
            saved("sherds").holding(Form::Sherds),
            saved("item").holding(Form::Stack),
        ]),
    ),
    (
        BlockEntityType::TrialSpawner,
        row(&[
            key("next_mob_spawns_at", Rule::Active(Fill::Long(0))),
            saved("spawn_data").holding(Form::SpawnData),
        ]),
    ),
    (
        BlockEntityType::Vault,
        row(&[always("shared_data", Fill::Compound).holding(Form::SharedData)]),
    ),
    (
        BlockEntityType::TestBlock,
        row(&[
            always("mode", Fill::Str("fail")),
            always("message", Fill::Str("")),
            always("powered", Fill::Byte(0)),
        ]),
    ),
    (
        BlockEntityType::TestInstanceBlock,
        row(&[
            always("data", Fill::InstanceData).holding(Form::InstanceData),
            saved("errors").holding(Form::Errors),
        ]),
    ),
    (BlockEntityType::CopperGolemStatue, row(&[])),
];

const fn find_row(mut rows: &[(BlockEntityType, Row)], kind: BlockEntityType) -> Row {
    while let [(candidate, row), rest @ ..] = rows {
        if *candidate as usize == kind as usize {
            return *row;
        }
        rows = rest;
    }
    NONE
}

static TABLE: [Row; BlockEntityType::ALL.len()] = {
    let mut table = [NONE; BlockEntityType::ALL.len()];
    let mut slots = table.as_mut_slice();
    let mut kinds: &[BlockEntityType] = BlockEntityType::ALL;
    while let ([slot, slots_rest @ ..], [kind, kinds_rest @ ..]) = (slots, kinds) {
        *slot = find_row(ROWS, *kind);
        slots = slots_rest;
        kinds = kinds_rest;
    }
    table
};

fn row_of(kind: BlockEntityType) -> Row {
    TABLE.get(kind as usize).copied().unwrap_or(NONE)
}

const COMMAND_BLOCK: &[Key] = &[
    always("Command", Fill::Str("")),
    always("SuccessCount", Fill::Int(0)),
    always("TrackOutput", Fill::Byte(1)),
    always("UpdateLastExecution", Fill::Byte(1)),
    always("powered", Fill::Byte(0)),
    always("conditionMet", Fill::Byte(0)),
    always("auto", Fill::Byte(0)),
    saved("CustomName").holding(Form::Text),
    saved("LastOutput").holding(Form::Text),
    saved("LastExecution"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrialSpawnerPhase {
    Active,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JigsawFront {
    Vertical,
    #[default]
    Horizontal,
}

const VERTICAL_ORIENTATIONS: [&str; 8] = [
    "up_north",
    "up_south",
    "up_east",
    "up_west",
    "down_north",
    "down_south",
    "down_east",
    "down_west",
];

impl JigsawFront {
    #[must_use]
    pub fn of_orientation(orientation: &str) -> Self {
        if VERTICAL_ORIENTATIONS.contains(&orientation) {
            JigsawFront::Vertical
        } else {
            JigsawFront::Horizontal
        }
    }
}

#[must_use]
pub fn has_update_packet(kind: BlockEntityType) -> bool {
    match kind {
        BlockEntityType::Piston => false,
        BlockEntityType::CopperGolemStatue => true,
        _ => !row_of(kind).sent.is_empty(),
    }
}

enum Number {
    Whole(i64),
    Fraction(f64),
}

fn number(tag: &NbtTag) -> Option<Number> {
    match tag {
        NbtTag::Byte(value) => Some(Number::Whole(i64::from(*value))),
        NbtTag::Short(value) => Some(Number::Whole(i64::from(*value))),
        NbtTag::Int(value) => Some(Number::Whole(i64::from(*value))),
        NbtTag::Long(value) => Some(Number::Whole(*value)),
        NbtTag::Float(value) => Some(Number::Fraction(f64::from(*value))),
        NbtTag::Double(value) => Some(Number::Fraction(*value)),
        _ => None,
    }
}

impl Number {
    fn whole(&self) -> i64 {
        match self {
            Number::Whole(value) => *value,
            Number::Fraction(value) => *value as i64,
        }
    }

    fn integer(&self, min: i64, max: i64) -> i64 {
        match self {
            Number::Whole(value) => *value,
            Number::Fraction(value) => (value.floor() as i64).clamp(min, max),
        }
    }

    fn fraction(&self) -> f64 {
        match self {
            Number::Whole(value) => *value as f64,
            Number::Fraction(value) => *value,
        }
    }
}

impl Fill {
    fn build(self) -> NbtTag {
        match self {
            Fill::Str(value) => NbtTag::from(value),
            Fill::Byte(value) => NbtTag::Byte(value),
            Fill::Short(value) | Fill::ShortOfInt(value) => NbtTag::Short(value),
            Fill::Int(value) => NbtTag::Int(value),
            Fill::Long(value) => NbtTag::Long(value),
            Fill::Float(value) => NbtTag::Float(value),
            Fill::Compound => NbtTag::Compound(NbtCompound::new()),
            Fill::List => NbtTag::List(Vec::new()),
            Fill::SignText => {
                let mut text = NbtCompound::new();
                text.put_byte("has_glowing_text", 0);
                text.put("color", "black");
                text.put_list("messages", vec![NbtTag::from(""); 4]);
                NbtTag::Compound(text)
            }
            Fill::Air => NbtTag::from(Block::Air.as_static_str()),
            Fill::InstanceData => {
                let mut data = NbtCompound::new();
                data.put("size", NbtTag::IntArray(vec![0; 3]));
                data.put_byte("ignore_entities", 0);
                data.put("rotation", "none");
                data.put("status", "cleared");
                NbtTag::Compound(data)
            }
        }
    }

    fn adopt(self, tag: NbtTag) -> NbtTag {
        let number = number(&tag);
        match (self, number) {
            (Fill::Byte(_), Some(value)) => {
                NbtTag::Byte(value.integer(i8::MIN.into(), i8::MAX.into()) as i8)
            }
            (Fill::Short(_), Some(value)) => {
                NbtTag::Short(value.integer(i16::MIN.into(), i16::MAX.into()) as i16)
            }
            (Fill::ShortOfInt(_), Some(value)) => {
                NbtTag::Short(value.integer(i32::MIN.into(), i32::MAX.into()) as i16)
            }
            (Fill::Int(_), Some(value)) => {
                NbtTag::Int(value.integer(i32::MIN.into(), i32::MAX.into()) as i32)
            }
            (Fill::Long(_), Some(value)) => NbtTag::Long(value.integer(i64::MIN, i64::MAX)),
            (Fill::Float(_), Some(value)) => NbtTag::Float(value.fraction() as f32),
            (Fill::Str(_), None) if matches!(tag, NbtTag::String(_)) => tag,
            (Fill::List, None) if matches!(tag, NbtTag::List(_)) => tag,
            (Fill::SignText, None) => SignText::repaired(tag).unwrap_or_else(|| self.build()),
            (Fill::Compound | Fill::InstanceData, None) if matches!(tag, NbtTag::Compound(_)) => {
                tag
            }
            (Fill::Air, None) if matches!(tag, NbtTag::Compound(_) | NbtTag::String(_)) => tag,
            _ => self.build(),
        }
    }
}

fn string_of(tag: &NbtTag) -> Option<&str> {
    match tag {
        NbtTag::String(text) => Some(text),
        _ => None,
    }
}

fn located(tag: Option<&NbtTag>) -> NbtTag {
    let location = tag
        .and_then(string_of)
        .and_then(|text| ResourceLocation::read(text).ok());
    NbtTag::String(
        location
            .map(|location| location.to_string())
            .unwrap_or_default(),
    )
}

fn loaded(rule: Rule, existing: Option<NbtTag>, front: JigsawFront) -> Option<NbtTag> {
    match rule {
        Rule::Saved => existing,
        Rule::SavedTrue => existing.map(|tag| Fill::Byte(0).adopt(tag)),
        Rule::Unread(fill) => Some(fill.build()),
        Rule::Always(fill) | Rule::Active(fill) => {
            Some(existing.map_or_else(|| fill.build(), |tag| fill.adopt(tag)))
        }
        Rule::Clamped { min, max, default } => {
            let value = existing.as_ref().and_then(number).map_or(default, |value| {
                (value.integer(i32::MIN.into(), i32::MAX.into()) as i32).clamp(min, max)
            });
            Some(NbtTag::Int(value))
        }
        Rule::OneOf(choices) => Some(
            existing
                .filter(|tag| string_of(tag).is_some_and(|text| choices.contains(text)))
                .unwrap_or_else(|| NbtTag::from(choices.default)),
        ),
        Rule::Location => Some(located(existing.as_ref())),
        Rule::Joint => {
            let default = match front {
                JigsawFront::Vertical => "rollable",
                JigsawFront::Horizontal => "aligned",
            };
            Some(
                existing
                    .filter(|tag| {
                        string_of(tag).is_some_and(|text| ["rollable", "aligned"].contains(&text))
                    })
                    .unwrap_or_else(|| NbtTag::from(default)),
            )
        }
        Rule::HitDirection => existing
            .as_ref()
            .and_then(number)
            .and_then(|face| i8::try_from(face.whole()).ok())
            .filter(|face| (0..=5).contains(face))
            .map(NbtTag::Byte),
    }
}

pub fn apply_load_defaults(kind: BlockEntityType, saved: &mut NbtCompound, front: JigsawFront) {
    load_keys(row_of(kind).sent, saved, front);
}

fn load_keys(keys: &[Key], saved: &mut NbtCompound, front: JigsawFront) {
    for key in keys {
        let existing = saved
            .child_tags
            .extract_if(.., |(name, _)| name == key.name)
            .next()
            .map(|(_, tag)| tag);
        if let Some(tag) = loaded(key.rule, existing, front) {
            saved.put(key.name, tag);
        }
    }
}

impl Rule {
    fn sends(self, tag: &NbtTag, phase: TrialSpawnerPhase) -> bool {
        match self {
            Rule::SavedTrue => matches!(tag, NbtTag::Byte(value) if *value != 0),
            Rule::Active(_) => phase == TrialSpawnerPhase::Active,
            _ => true,
        }
    }
}

#[must_use]
pub fn client_data(
    kind: BlockEntityType,
    saved: &NbtCompound,
    phase: TrialSpawnerPhase,
) -> NbtCompound {
    let sent = row_of(kind).sent;
    let mut data = NbtCompound::new();
    for (name, tag) in &saved.child_tags {
        if sent
            .iter()
            .any(|key| key.name == name && key.rule.sends(tag, phase))
        {
            data.put(name, tag.clone());
        }
    }
    for key in sent {
        let tag = match key.rule {
            Rule::Always(Fill::Compound) => NbtTag::Compound(NbtCompound::new()),
            Rule::Active(_) if phase == TrialSpawnerPhase::Active => NbtTag::Long(0),
            _ => continue,
        };
        if data.get(key.name).is_none() {
            data.put(key.name, tag);
        }
    }
    data
}

#[must_use]
pub fn command_block_edit_data(mut saved: NbtCompound) -> NbtCompound {
    load_keys(COMMAND_BLOCK, &mut saved, JigsawFront::default());
    let tracks_output = saved.get_byte("TrackOutput").is_some_and(|flag| flag != 0);
    let tracks_execution = saved
        .get_byte("UpdateLastExecution")
        .is_some_and(|flag| flag != 0);
    saved.child_tags.retain(|(name, _)| {
        COMMAND_BLOCK.iter().any(|key| key.name == name)
            && (name != "LastOutput" || tracks_output)
            && (name != "LastExecution" || tracks_execution)
    });
    saved
}

pub(crate) fn client_form(kind: BlockEntityType, saved: &NbtCompound) -> Option<Box<NbtCompound>> {
    let keys = match kind {
        BlockEntityType::CommandBlock => COMMAND_BLOCK,
        _ => row_of(kind).sent,
    };
    let mut differs = false;
    let mut filtered = NbtCompound::new();
    for (name, tag) in &saved.child_tags {
        let Some(key) = keys.iter().find(|key| key.name == name) else {
            continue;
        };
        let value = key.form.client(tag).or_else(|| match key.rule {
            Rule::Always(fill) => Some(fill.build()),
            _ => None,
        });
        differs |= value.as_ref().is_none_or(|value| !same(value, tag));
        if let Some(value) = value {
            filtered.put(name, value);
        }
    }
    differs.then(|| Box::new(filtered))
}

pub(crate) fn with_client_values(
    kind: BlockEntityType,
    saved: &NbtCompound,
    client: &NbtCompound,
) -> NbtCompound {
    let mut known = saved.clone();
    known
        .child_tags
        .retain(|(name, _)| row_of(kind).sent.iter().all(|key| key.name != name));
    known.child_tags.extend(client.child_tags.iter().cloned());
    known
}

pub(crate) fn invalid_keys(
    kind: BlockEntityType,
    saved: &NbtCompound,
) -> impl Iterator<Item = &'static str> {
    row_of(kind)
        .sent
        .iter()
        .filter(|key| {
            saved.get(key.name).is_some_and(|tag| {
                key.form
                    .client(tag)
                    .is_none_or(|client| loses(tag, &client))
            })
        })
        .map(|key| key.name)
}

fn loses(saved: &NbtTag, client: &NbtTag) -> bool {
    match (saved, client) {
        (NbtTag::Compound(saved), NbtTag::Compound(client)) => saved
            .child_tags
            .iter()
            .any(|(key, value)| client.get(key).is_none_or(|kept| loses(value, kept))),
        (NbtTag::List(saved), NbtTag::List(client)) => {
            saved.len() > client.len()
                || saved
                    .iter()
                    .zip(client)
                    .any(|(value, kept)| loses(value, kept))
        }
        _ => false,
    }
}

fn same(left: &NbtTag, right: &NbtTag) -> bool {
    match (left, right) {
        (NbtTag::Compound(left), NbtTag::Compound(right)) => {
            left.child_tags.len() == right.child_tags.len()
                && left
                    .child_tags
                    .iter()
                    .all(|(key, value)| right.get(key).is_some_and(|other| same(value, other)))
        }
        (NbtTag::List(left), NbtTag::List(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| same(left, right))
        }
        _ => left == right,
    }
}

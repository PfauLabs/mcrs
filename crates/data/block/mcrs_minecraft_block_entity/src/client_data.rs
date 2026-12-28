use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};

use crate::SignText;
use crate::client_form::{
    Form, INSTANCE_DATA, INSTANCE_ERRORS, PROFILE, SHARED_DATA, SPAWN_DATA, location,
};
use crate::sign_text::number;

#[derive(Clone, Copy)]
pub(crate) enum Fill {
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
pub(crate) enum Loot {
    Never,
    Table,
    Stacks(&'static str),
}

#[derive(Clone, Copy)]
struct Row {
    sent: &'static [Key],
    loot: Loot,
    update: bool,
}

impl Row {
    const fn looting(self, loot: Loot) -> Row {
        Row { loot, ..self }
    }

    const fn without_update(self) -> Row {
        Row {
            update: false,
            ..self
        }
    }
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
    Row {
        sent,
        loot: Loot::Never,
        update: true,
    }
}

const NONE: Row = row(&[]).without_update();
const CONTAINER: Row = NONE.looting(Loot::Stacks("Items"));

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
            saved("SpawnData").holding(SPAWN_DATA),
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
        ])
        .without_update(),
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
            saved("profile").holding(PROFILE),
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
        ])
        .looting(Loot::Table),
    ),
    (
        BlockEntityType::DecoratedPot,
        row(&[
            saved("sherds").holding(Form::Sherds),
            saved("item").holding(Form::Stack),
        ])
        .looting(Loot::Stacks("item")),
    ),
    (
        BlockEntityType::TrialSpawner,
        row(&[
            key("next_mob_spawns_at", Rule::Active(Fill::Long(0))),
            saved("spawn_data").holding(SPAWN_DATA),
        ]),
    ),
    (
        BlockEntityType::Vault,
        row(&[always("shared_data", Fill::Compound).holding(SHARED_DATA)]),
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
            always("data", Fill::InstanceData).holding(INSTANCE_DATA),
            saved("errors").holding(INSTANCE_ERRORS),
        ]),
    ),
    (BlockEntityType::CopperGolemStatue, row(&[])),
    (BlockEntityType::Chest, CONTAINER),
    (BlockEntityType::TrappedChest, CONTAINER),
    (BlockEntityType::Barrel, CONTAINER),
    (BlockEntityType::ShulkerBox, CONTAINER),
    (BlockEntityType::Dispenser, CONTAINER),
    (BlockEntityType::Dropper, CONTAINER),
    (BlockEntityType::Crafter, CONTAINER),
    (BlockEntityType::Hopper, CONTAINER),
    (BlockEntityType::Furnace, NONE),
    (BlockEntityType::EnderChest, NONE),
    (BlockEntityType::Jukebox, NONE),
    (BlockEntityType::BrewingStand, NONE),
    (BlockEntityType::EnchantingTable, NONE),
    (BlockEntityType::EndPortal, NONE),
    (BlockEntityType::DaylightDetector, NONE),
    (BlockEntityType::Comparator, NONE),
    (BlockEntityType::CommandBlock, NONE),
    (BlockEntityType::Smoker, NONE),
    (BlockEntityType::BlastFurnace, NONE),
    (BlockEntityType::Lectern, NONE),
    (BlockEntityType::Bell, NONE),
    (BlockEntityType::Beehive, NONE),
    (BlockEntityType::SculkSensor, NONE),
    (BlockEntityType::CalibratedSculkSensor, NONE),
    (BlockEntityType::SculkCatalyst, NONE),
    (BlockEntityType::SculkShrieker, NONE),
    (BlockEntityType::ChiseledBookshelf, NONE),
    (BlockEntityType::PotentSulfur, NONE),
];

const fn find_row(mut rows: &[(BlockEntityType, Row)], kind: BlockEntityType) -> Option<Row> {
    while let [(candidate, row), rest @ ..] = rows {
        if *candidate as usize == kind as usize {
            return Some(*row);
        }
        rows = rest;
    }
    None
}

static TABLE: [Option<Row>; BlockEntityType::ALL.len()] = {
    let mut table = [None; BlockEntityType::ALL.len()];
    let mut slots = table.as_mut_slice();
    let mut kinds: &[BlockEntityType] = BlockEntityType::ALL;
    while let ([slot, slots_rest @ ..], [kind, kinds_rest @ ..]) = (slots, kinds) {
        *slot = find_row(ROWS, *kind);
        slots = slots_rest;
        kinds = kinds_rest;
    }
    table
};

fn find(kind: BlockEntityType) -> Option<Row> {
    TABLE.get(kind as usize).copied().flatten()
}

fn row_of(kind: BlockEntityType) -> Row {
    find(kind).unwrap_or(NONE)
}

pub(crate) fn is_modelled(kind: BlockEntityType) -> bool {
    find(kind).is_some()
}

pub(crate) fn loot_of(kind: BlockEntityType) -> Loot {
    row_of(kind).loot
}

#[must_use]
pub fn is_loot_container(kind: BlockEntityType) -> bool {
    matches!(loot_of(kind), Loot::Stacks(_))
}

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

impl JigsawFront {
    #[must_use]
    pub fn of(front: Direction) -> Self {
        match front {
            Direction::Up | Direction::Down => JigsawFront::Vertical,
            _ => JigsawFront::Horizontal,
        }
    }

    #[must_use]
    pub fn of_orientation(orientation: &str) -> Self {
        orientation
            .split_once('_')
            .and_then(|(front, _)| Direction::from_name(front))
            .map(Self::of)
            .unwrap_or_default()
    }
}

#[must_use]
pub fn has_update_packet(kind: BlockEntityType) -> bool {
    row_of(kind).update
}

impl Fill {
    pub(crate) fn build(self) -> NbtTag {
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
                .filter(|tag| {
                    tag.extract_string()
                        .is_some_and(|text| choices.contains(text))
                })
                .unwrap_or_else(|| NbtTag::from(choices.default)),
        ),
        Rule::Location => Some(NbtTag::String(
            existing
                .as_ref()
                .and_then(NbtTag::extract_string)
                .and_then(location)
                .unwrap_or_default(),
        )),
        Rule::Joint => {
            let default = match front {
                JigsawFront::Vertical => "rollable",
                JigsawFront::Horizontal => "aligned",
            };
            Some(
                existing
                    .filter(|tag| {
                        tag.extract_string()
                            .is_some_and(|text| ["rollable", "aligned"].contains(&text))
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

pub(crate) fn apply_load_defaults(
    kind: BlockEntityType,
    saved: &mut NbtCompound,
    front: JigsawFront,
) {
    for key in row_of(kind).sent {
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

pub(crate) fn sent_data(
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

pub(crate) struct ClientForm {
    pub(crate) differs: Option<Box<NbtCompound>>,
    pub(crate) unread: Option<&'static str>,
}

pub(crate) fn client_form(kind: BlockEntityType, saved: &NbtCompound) -> ClientForm {
    let keys = row_of(kind).sent;
    let mut differs = false;
    let mut unread = None;
    let mut filtered = NbtCompound::new();
    for (name, tag) in &saved.child_tags {
        let Some(key) = keys.iter().find(|key| key.name == name) else {
            continue;
        };
        let mut lost = false;
        let read = key.form.client(tag, &mut lost);
        if lost {
            unread.get_or_insert(key.name);
        }
        let value = read.or_else(|| match key.rule {
            Rule::Always(fill) => Some(fill.build()),
            _ => None,
        });
        differs |= value.as_ref().is_none_or(|value| !same(value, tag));
        if let Some(value) = value {
            filtered.put(name, value);
        }
    }
    ClientForm {
        differs: differs.then(|| Box::new(filtered)),
        unread,
    }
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

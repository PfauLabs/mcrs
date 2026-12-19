use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_resource::ResourceLocation;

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
    AirState,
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UpdatePacket {
    Absent,
    Present,
}

#[derive(Clone, Copy)]
struct Row {
    sent: &'static [Key],
    update_packet: UpdatePacket,
}

const fn saved(name: &'static str) -> Key {
    Key {
        name,
        rule: Rule::Saved,
    }
}

const fn saved_true(name: &'static str) -> Key {
    Key {
        name,
        rule: Rule::SavedTrue,
    }
}

const fn always(name: &'static str, fill: Fill) -> Key {
    Key {
        name,
        rule: Rule::Always(fill),
    }
}

const fn clamped(name: &'static str, min: i32, max: i32, default: i32) -> Key {
    Key {
        name,
        rule: Rule::Clamped { min, max, default },
    }
}

const fn one_of(name: &'static str, choices: Choices) -> Key {
    Key {
        name,
        rule: Rule::OneOf(choices),
    }
}

const fn row(sent: &'static [Key], update_packet: UpdatePacket) -> Row {
    Row {
        sent,
        update_packet,
    }
}

const NONE: Row = row(&[], UpdatePacket::Absent);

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

const SIGN: Row = row(
    &[
        always("front_text", Fill::SignText),
        always("back_text", Fill::SignText),
        always("is_waxed", Fill::Byte(0)),
        saved_true("allow_op_features"),
    ],
    UpdatePacket::Present,
);

const ROWS: &[(BlockEntityType, Row)] = &[
    (BlockEntityType::Sign, SIGN),
    (BlockEntityType::HangingSign, SIGN),
    (
        BlockEntityType::MobSpawner,
        row(
            &[
                always("Delay", Fill::Short(20)),
                always("MinSpawnDelay", Fill::ShortOfInt(200)),
                always("MaxSpawnDelay", Fill::ShortOfInt(800)),
                always("SpawnCount", Fill::ShortOfInt(4)),
                always("MaxNearbyEntities", Fill::ShortOfInt(6)),
                always("RequiredPlayerRange", Fill::ShortOfInt(16)),
                always("SpawnRange", Fill::ShortOfInt(4)),
                saved("SpawnData"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::CreakingHeart,
        row(&[saved("creaking")], UpdatePacket::Present),
    ),
    (
        BlockEntityType::Piston,
        row(
            &[
                always("blockState", Fill::AirState),
                always("facing", Fill::Byte(0)),
                always("progress", Fill::Float(0.0)),
                always("extending", Fill::Byte(0)),
                always("source", Fill::Byte(0)),
            ],
            UpdatePacket::Absent,
        ),
    ),
    (
        BlockEntityType::Beacon,
        row(
            &[
                Key {
                    name: "Levels",
                    rule: Rule::Unread(Fill::Int(0)),
                },
                saved("primary_effect"),
                saved("secondary_effect"),
                saved("CustomName"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::Skull,
        row(
            &[
                saved("profile"),
                saved("note_block_sound"),
                saved("custom_name"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::Banner,
        row(
            &[
                always("components", Fill::Compound),
                saved("patterns"),
                saved("CustomName"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::StructureBlock,
        row(
            &[
                Key {
                    name: "name",
                    rule: Rule::Location,
                },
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
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::EndGateway,
        row(
            &[
                always("Age", Fill::Long(0)),
                saved("exit_portal"),
                saved_true("ExactTeleport"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::Conduit,
        row(&[saved("Target")], UpdatePacket::Present),
    ),
    (
        BlockEntityType::Jigsaw,
        row(
            &[
                always("name", Fill::Str("minecraft:empty")),
                always("target", Fill::Str("minecraft:empty")),
                always("pool", Fill::Str("minecraft:empty")),
                always("final_state", Fill::Str("minecraft:air")),
                Key {
                    name: "joint",
                    rule: Rule::Joint,
                },
                always("placement_priority", Fill::Int(0)),
                always("selection_priority", Fill::Int(0)),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::Campfire,
        row(&[always("Items", Fill::List)], UpdatePacket::Present),
    ),
    (
        BlockEntityType::Shelf,
        row(
            &[
                always("Items", Fill::List),
                always("align_items_to_bottom", Fill::Byte(0)),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::BrushableBlock,
        row(
            &[
                Key {
                    name: "hit_direction",
                    rule: Rule::HitDirection,
                },
                saved("item"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::DecoratedPot,
        row(&[saved("sherds"), saved("item")], UpdatePacket::Present),
    ),
    (
        BlockEntityType::TrialSpawner,
        row(
            &[
                Key {
                    name: "next_mob_spawns_at",
                    rule: Rule::Active(Fill::Long(0)),
                },
                saved("spawn_data"),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::Vault,
        row(
            &[always("shared_data", Fill::Compound)],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::TestBlock,
        row(
            &[
                always("mode", Fill::Str("fail")),
                always("message", Fill::Str("")),
                always("powered", Fill::Byte(0)),
            ],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::TestInstanceBlock,
        row(
            &[always("data", Fill::InstanceData), saved("errors")],
            UpdatePacket::Present,
        ),
    ),
    (
        BlockEntityType::CopperGolemStatue,
        row(&[], UpdatePacket::Present),
    ),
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

const COMMAND_BLOCK_STRIPPED: [&str; 5] = ["id", "x", "y", "z", "components"];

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
    row_of(kind).update_packet == UpdatePacket::Present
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
            Fill::AirState => {
                let mut state = NbtCompound::new();
                state.put("Name", "minecraft:air");
                NbtTag::Compound(state)
            }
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
            (Fill::Compound | Fill::SignText | Fill::AirState | Fill::InstanceData, None)
                if matches!(tag, NbtTag::Compound(_)) =>
            {
                tag
            }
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
        Rule::Saved | Rule::SavedTrue => existing,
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

#[must_use]
pub fn client_data(
    kind: BlockEntityType,
    mut saved: NbtCompound,
    phase: TrialSpawnerPhase,
) -> NbtCompound {
    let sent = row_of(kind).sent;
    saved.child_tags.retain(|(name, tag)| {
        sent.iter()
            .any(|key| key.name == name && key.rule.sends(tag, phase))
    });
    for key in sent {
        let tag = match key.rule {
            Rule::Always(Fill::Compound) => NbtTag::Compound(NbtCompound::new()),
            Rule::Active(_) if phase == TrialSpawnerPhase::Active => NbtTag::Long(0),
            _ => continue,
        };
        if saved.get(key.name).is_none() {
            saved.child_tags.push((key.name.into(), tag));
        }
    }
    saved
}

#[must_use]
pub fn command_block_edit_data(mut saved: NbtCompound) -> NbtCompound {
    let tracks_output = saved.get_byte("TrackOutput").is_some_and(|flag| flag != 0);
    let tracks_execution = saved
        .get_byte("UpdateLastExecution")
        .is_some_and(|flag| flag != 0);
    saved.child_tags.retain(|(name, _)| {
        !COMMAND_BLOCK_STRIPPED.contains(&name.as_str())
            && (name != "LastOutput" || tracks_output)
            && (name != "LastExecution" || tracks_execution)
    });
    saved
}

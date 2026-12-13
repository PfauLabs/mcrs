use crate::block::{BlockLookup, BlockPredicateArgument, BlockStateArgument};
use crate::entity::EntityArgument;
use crate::error::{ArgumentError, CommandSyntaxError};
use crate::loot_argument::LootArgument;
use crate::nbt_compound_argument::NbtCompoundArgument;
use crate::nbt_path_argument::NbtPathArgument;
use crate::suggested_argument::SuggestedArgument;
use core::fmt;
use mcrs_command::{ArgumentSet, ContextView};
use mcrs_command_graph::{Contains, Graph};
use mcrs_command_reader::{
    Argument, BoolArgument, DoubleArgument, FloatArgument, IntegerArgument, LongArgument, Reader,
    StringArgument,
};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};
use mcrs_minecraft_block_key::registry_keys::BLOCK;
use mcrs_minecraft_command::{Lookup, LootKind, PermissionCheck, Source, WireArgument};
use mcrs_minecraft_command_argument::{
    DimensionArgument, EntityAnchorArgument, GameModeArgument, HeightmapArgument,
    PlayerNameArgument, ResourceArgument, ResourceLocationArgument, ResourceOrTagArgument,
    TimeArgument, TimeLookup, TimeMarkerArgument, TimelineArgument,
};
use mcrs_minecraft_command_coordinate::{
    BlockPosArgument, ColumnPosArgument, RotationArgument, SwizzleArgument, Vec2Argument,
    Vec3Argument,
};
use mcrs_minecraft_command_tree::{ArgumentParser, NumberRange, ParserProperties, SuggestionType};
use mcrs_minecraft_keys::command_argument_type as parser;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::VarInt;
use std::borrow::Cow;

pub type VanillaGraph<H> = Graph<VanillaArgument, PermissionCheck, H>;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum VanillaArgument {
    Bool(BoolArgument),
    Integer(IntegerArgument),
    Long(LongArgument),
    Float(FloatArgument),
    Double(DoubleArgument),
    String(StringArgument),
    Entity(EntityArgument),
    Vec2(Vec2Argument),
    SuggestedFloat(SuggestedArgument<FloatArgument>),
    SuggestedTime(SuggestedArgument<TimeArgument>),
    Vec3(Vec3Argument),
    Rotation(RotationArgument),
    ResourceLocationBuf(ResourceLocationArgument),
    EntityAnchor(EntityAnchorArgument),
    Dimension(DimensionArgument),
    GameMode(GameModeArgument),
    ResourceOrTag(ResourceOrTagArgument),
    BlockPos(BlockPosArgument),
    ColumnPos(ColumnPosArgument),
    BlockState(BlockStateArgument),
    Swizzle(SwizzleArgument),
    Heightmap(HeightmapArgument),
    BlockPredicate(BlockPredicateArgument),
    Time(TimeArgument),
    Resource(ResourceArgument),
    TimeMarker(TimeMarkerArgument),
    Timeline(TimelineArgument),
    PlayerName(PlayerNameArgument),
    NbtCompound(NbtCompoundArgument),
    NbtPath(NbtPathArgument),
    Loot(LootArgument),
}

macro_rules! variant_conversions {
    ($($variant:ident($ty:ty))+) => {
        $(
            impl From<$ty> for VanillaArgument {
                fn from(argument: $ty) -> Self {
                    VanillaArgument::$variant(argument)
                }
            }

            impl Contains<$ty> for VanillaArgument {
                fn get(&self) -> Option<&$ty> {
                    match self {
                        VanillaArgument::$variant(argument) => Some(argument),
                        _ => None,
                    }
                }
            }
        )+
    };
}

variant_conversions! {
    Bool(BoolArgument)
    Integer(IntegerArgument)
    Long(LongArgument)
    Float(FloatArgument)
    Double(DoubleArgument)
    String(StringArgument)
    Entity(EntityArgument)
    Vec2(Vec2Argument)
    SuggestedFloat(SuggestedArgument<FloatArgument>)
    SuggestedTime(SuggestedArgument<TimeArgument>)
    Vec3(Vec3Argument)
    Rotation(RotationArgument)
    ResourceLocationBuf(ResourceLocationArgument)
    EntityAnchor(EntityAnchorArgument)
    Dimension(DimensionArgument)
    GameMode(GameModeArgument)
    ResourceOrTag(ResourceOrTagArgument)
    BlockPos(BlockPosArgument)
    ColumnPos(ColumnPosArgument)
    BlockState(BlockStateArgument)
    Swizzle(SwizzleArgument)
    Heightmap(HeightmapArgument)
    BlockPredicate(BlockPredicateArgument)
    Time(TimeArgument)
    Resource(ResourceArgument)
    TimeMarker(TimeMarkerArgument)
    Timeline(TimelineArgument)
    PlayerName(PlayerNameArgument)
    NbtCompound(NbtCompoundArgument)
    NbtPath(NbtPathArgument)
    Loot(LootArgument)
}

fn check<S, A: Argument<S>>(
    argument: &A,
    input: &str,
    start: usize,
    source: &S,
) -> Result<usize, CommandSyntaxError>
where
    ArgumentError: From<A::Error>,
{
    let mut reader = Reader::at(input, start);
    argument
        .parse(&mut reader, source)
        .map_err(SyntaxError::map_into)?;
    Ok(reader.cursor())
}

impl<L: VanillaLookup> ArgumentSet<Source<'_, L>> for VanillaArgument {
    type Error = ArgumentError;
    type Tooltip = &'static str;

    fn check(
        &self,
        input: &str,
        start: usize,
        source: &Source<'_, L>,
    ) -> Result<usize, CommandSyntaxError> {
        match self {
            VanillaArgument::Bool(argument) => check(argument, input, start, source),
            VanillaArgument::Integer(argument) => check(argument, input, start, source),
            VanillaArgument::Long(argument) => check(argument, input, start, source),
            VanillaArgument::Float(argument) => check(argument, input, start, source),
            VanillaArgument::Double(argument) => check(argument, input, start, source),
            VanillaArgument::String(argument) => check(argument, input, start, source),
            VanillaArgument::Entity(argument) => check(argument, input, start, source),
            VanillaArgument::Vec2(argument) => check(argument, input, start, source),
            VanillaArgument::SuggestedFloat(argument) => check(argument, input, start, source),
            VanillaArgument::SuggestedTime(argument) => check(argument, input, start, source),
            VanillaArgument::Vec3(argument) => check(argument, input, start, source),
            VanillaArgument::Rotation(argument) => check(argument, input, start, source),
            VanillaArgument::ResourceLocationBuf(argument) => check(argument, input, start, source),
            VanillaArgument::EntityAnchor(argument) => check(argument, input, start, source),
            VanillaArgument::Dimension(argument) => check(argument, input, start, source),
            VanillaArgument::GameMode(argument) => check(argument, input, start, source),
            VanillaArgument::ResourceOrTag(argument) => check(argument, input, start, source),
            VanillaArgument::BlockPos(argument) => check(argument, input, start, source),
            VanillaArgument::ColumnPos(argument) => check(argument, input, start, source),
            VanillaArgument::BlockState(argument) => check(argument, input, start, source),
            VanillaArgument::Swizzle(argument) => check(argument, input, start, source),
            VanillaArgument::Heightmap(argument) => check(argument, input, start, source),
            VanillaArgument::BlockPredicate(argument) => check(argument, input, start, source),
            VanillaArgument::Time(argument) => check(argument, input, start, source),
            VanillaArgument::Resource(argument) => check(argument, input, start, source),
            VanillaArgument::TimeMarker(argument) => check(argument, input, start, source),
            VanillaArgument::Timeline(argument) => check(argument, input, start, source),
            VanillaArgument::PlayerName(argument) => check(argument, input, start, source),
            VanillaArgument::NbtCompound(argument) => check(argument, input, start, source),
            VanillaArgument::NbtPath(argument) => check(argument, input, start, source),
            VanillaArgument::Loot(argument) => check(argument, input, start, source),
        }
    }

    fn suggest<'t>(
        &'t self,
        source: &'t Source<'_, L>,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, &'static str>,
    ) {
        match self {
            VanillaArgument::Bool(_) => BoolArgument::suggest(builder),
            VanillaArgument::Entity(argument) => argument.suggest(source, builder),
            VanillaArgument::Vec2(argument) => argument.suggest(builder),
            VanillaArgument::Vec3(argument) => argument.suggest(builder),
            VanillaArgument::EntityAnchor(_) => EntityAnchorArgument::suggest(builder),
            VanillaArgument::Dimension(_) => DimensionArgument::suggest(source, builder),
            VanillaArgument::GameMode(_) => GameModeArgument::suggest(builder),
            VanillaArgument::ResourceOrTag(argument) => argument.suggest(source, builder),
            VanillaArgument::BlockPos(_) => BlockPosArgument::suggest(builder),
            VanillaArgument::Heightmap(_) => HeightmapArgument::suggest(builder),
            VanillaArgument::BlockPredicate(_) => BlockPredicateArgument::suggest(source, builder),
            VanillaArgument::BlockState(_) => BlockStateArgument::suggest(source, builder),
            VanillaArgument::Time(_) => TimeArgument::suggest(builder),
            VanillaArgument::Resource(argument) => argument.suggest(source, builder),
            VanillaArgument::TimeMarker(argument) => argument.suggest(source, context, builder),
            VanillaArgument::Timeline(argument) => argument.suggest(source, context, builder),
            VanillaArgument::PlayerName(argument) => argument.suggest(source, builder),
            VanillaArgument::Loot(argument) => argument.suggest(source, builder),
            VanillaArgument::Swizzle(_)
            | VanillaArgument::Integer(_)
            | VanillaArgument::Long(_)
            | VanillaArgument::Float(_)
            | VanillaArgument::SuggestedFloat(_)
            | VanillaArgument::SuggestedTime(_)
            | VanillaArgument::Double(_)
            | VanillaArgument::String(_)
            | VanillaArgument::Rotation(_)
            | VanillaArgument::ResourceLocationBuf(_)
            | VanillaArgument::ColumnPos(_)
            | VanillaArgument::NbtCompound(_)
            | VanillaArgument::NbtPath(_) => {}
        }
    }
}

const ASK_SERVER: ResourceLocation<'static> = mcrs_minecraft_resource::rl!("minecraft:ask_server");

fn range<T>((min, max): (Option<T>, Option<T>)) -> NumberRange<T> {
    NumberRange { min, max }
}

fn limits<T: Copy>(range: &NumberRange<T>, any: (T, T)) -> (T, T) {
    (range.min.unwrap_or(any.0), range.max.unwrap_or(any.1))
}

const UNIT_ARGUMENTS: [VanillaArgument; 13] = [
    VanillaArgument::Rotation(RotationArgument),
    VanillaArgument::ResourceLocationBuf(ResourceLocationArgument),
    VanillaArgument::EntityAnchor(EntityAnchorArgument),
    VanillaArgument::Dimension(DimensionArgument),
    VanillaArgument::GameMode(GameModeArgument),
    VanillaArgument::BlockPos(BlockPosArgument),
    VanillaArgument::ColumnPos(ColumnPosArgument),
    VanillaArgument::BlockState(BlockStateArgument),
    VanillaArgument::Swizzle(SwizzleArgument),
    VanillaArgument::Heightmap(HeightmapArgument),
    VanillaArgument::BlockPredicate(BlockPredicateArgument),
    VanillaArgument::NbtCompound(NbtCompoundArgument),
    VanillaArgument::NbtPath(NbtPathArgument),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownParser(pub ResourceLocation<'static>);

impl fmt::Display for UnknownParser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the argument parser {} has no registry id", self.0)
    }
}

impl core::error::Error for UnknownParser {}

fn parser_id(key: ResourceLocation<'static>) -> Result<VarInt, UnknownParser> {
    parser::ENTRIES
        .iter()
        .position(|&entry| entry == key)
        .and_then(|index| i32::try_from(index).ok())
        .map(VarInt)
        .ok_or(UnknownParser(key))
}

impl VanillaArgument {
    pub(crate) fn registry(&self) -> Option<ResourceLocation<'static>> {
        match self {
            VanillaArgument::ResourceOrTag(argument) => Some(argument.registry),
            VanillaArgument::Resource(argument) => Some(argument.registry),
            VanillaArgument::Timeline(_) => Some(TimelineArgument::RESOURCE.registry),
            VanillaArgument::Loot(argument) => Some(argument.kind.registry()),
            VanillaArgument::BlockPredicate(_) | VanillaArgument::BlockState(_) => {
                Some(BLOCK.location())
            }
            _ => None,
        }
    }

    pub(crate) fn from_wire(
        parser: &ArgumentParser<'_>,
        registry: impl Fn(ResourceLocation<'_>) -> Option<ResourceLocation<'static>>,
    ) -> Option<Self> {
        let key = usize::try_from(parser.id.0)
            .ok()
            .and_then(|index| parser::ENTRIES.get(index))
            .copied()?;
        let argument = match (key, &parser.properties) {
            (key, ParserProperties::None) if key == parser::BOOL => BoolArgument.into(),
            (key, ParserProperties::Integer(range)) if key == parser::INTEGER => {
                let (min, max) =
                    limits(range, (IntegerArgument::ANY.min, IntegerArgument::ANY.max));
                IntegerArgument { min, max }.into()
            }
            (key, ParserProperties::Long(range)) if key == parser::LONG => {
                let (min, max) = limits(range, (LongArgument::ANY.min, LongArgument::ANY.max));
                LongArgument { min, max }.into()
            }
            (key, ParserProperties::Float(range)) if key == parser::FLOAT => {
                let (min, max) = limits(range, (FloatArgument::ANY.min, FloatArgument::ANY.max));
                FloatArgument { min, max }.into()
            }
            (key, ParserProperties::Double(range)) if key == parser::DOUBLE => {
                let (min, max) = limits(range, (DoubleArgument::ANY.min, DoubleArgument::ANY.max));
                DoubleArgument { min, max }.into()
            }
            (key, ParserProperties::None) if key == parser::WORD => StringArgument::Word.into(),
            (key, ParserProperties::None) if key == parser::QUOTED_STRING => {
                StringArgument::Phrase.into()
            }
            (key, ParserProperties::None) if key == parser::GREEDY_STRING => {
                StringArgument::Greedy.into()
            }
            (key, ParserProperties::Center(center)) if key == parser::VEC2 => {
                Vec2Argument { center: *center }.into()
            }
            (key, ParserProperties::Center(center)) if key == parser::VEC3 => {
                Vec3Argument { center: *center }.into()
            }
            (
                key,
                &ParserProperties::Entity {
                    single,
                    players_only,
                },
            ) if key == parser::ENTITY => EntityArgument {
                single,
                players_only,
            }
            .into(),
            (key, ParserProperties::Registry(name)) if key == parser::RESOURCE_OR_TAG => {
                ResourceOrTagArgument {
                    registry: registry(*name)?,
                }
                .into()
            }
            (key, ParserProperties::Registry(name)) if key == parser::RESOURCE => {
                ResourceArgument {
                    registry: registry(*name)?,
                }
                .into()
            }
            (key, ParserProperties::Time(range)) if key == parser::TIME => TimeArgument {
                min: range.min.unwrap_or(i32::MIN),
                max: range.max.unwrap_or(i32::MAX),
            }
            .into(),
            (key, &ParserProperties::ContextKeySet(id)) => {
                let kind = match key {
                    key if key == parser::LOOT_TABLE => LootKind::Table,
                    key if key == parser::LOOT_PREDICATE => LootKind::Predicate,
                    key if key == parser::LOOT_MODIFIER => LootKind::Modifier,
                    _ => return None,
                };
                let key_set = ContextKeySet::from_protocol_id(u16::try_from(id.0).ok()?)?;
                LootArgument { kind, key_set }.into()
            }
            (_, ParserProperties::None) => UNIT_ARGUMENTS
                .into_iter()
                .find(|argument| argument.wire().is_ok_and(|wire| wire.id == parser.id))?,
            _ => return None,
        };
        Some(argument)
    }
}

impl WireArgument for VanillaArgument {
    type WireError = UnknownParser;

    fn suggestion_type(&self) -> Option<SuggestionType<'static>> {
        match self {
            VanillaArgument::TimeMarker(_)
            | VanillaArgument::Timeline(_)
            | VanillaArgument::PlayerName(_) => Some(SuggestionType::Key(ASK_SERVER)),
            VanillaArgument::SuggestedFloat(SuggestedArgument { strings, .. })
            | VanillaArgument::SuggestedTime(SuggestedArgument { strings, .. }) => Some(
                SuggestionType::Literal(strings.iter().map(|&text| Cow::Borrowed(text)).collect()),
            ),
            _ => None,
        }
    }

    fn wire(&self) -> Result<ArgumentParser<'static>, UnknownParser> {
        let registry = |registry: ResourceLocation<'static>| ParserProperties::Registry(registry);
        let (key, properties) = match *self {
            VanillaArgument::Bool(_) => (parser::BOOL, ParserProperties::None),
            VanillaArgument::Integer(argument) => (
                parser::INTEGER,
                ParserProperties::Integer(range(argument.limits())),
            ),
            VanillaArgument::Long(argument) => (
                parser::LONG,
                ParserProperties::Long(range(argument.limits())),
            ),
            VanillaArgument::Float(argument) => (
                parser::FLOAT,
                ParserProperties::Float(range(argument.limits())),
            ),
            VanillaArgument::Double(argument) => (
                parser::DOUBLE,
                ParserProperties::Double(range(argument.limits())),
            ),
            VanillaArgument::String(mode) => (
                match mode {
                    StringArgument::Word => parser::WORD,
                    StringArgument::Phrase => parser::QUOTED_STRING,
                    StringArgument::Greedy => parser::GREEDY_STRING,
                },
                ParserProperties::None,
            ),
            VanillaArgument::Entity(argument) => (
                parser::ENTITY,
                ParserProperties::Entity {
                    single: argument.single,
                    players_only: argument.players_only,
                },
            ),
            VanillaArgument::Vec2(argument) => {
                (parser::VEC2, ParserProperties::Center(argument.center))
            }
            VanillaArgument::SuggestedFloat(suggested) => {
                return VanillaArgument::Float(suggested.argument).wire();
            }
            VanillaArgument::SuggestedTime(suggested) => {
                return VanillaArgument::Time(suggested.argument).wire();
            }
            VanillaArgument::Vec3(argument) => {
                (parser::VEC3, ParserProperties::Center(argument.center))
            }
            VanillaArgument::Rotation(_) => (parser::ROTATION, ParserProperties::None),
            VanillaArgument::ResourceLocationBuf(_) => {
                (parser::RESOURCE_LOCATION, ParserProperties::None)
            }
            VanillaArgument::EntityAnchor(_) => (parser::ENTITY_ANCHOR, ParserProperties::None),
            VanillaArgument::Dimension(_) => (parser::DIMENSION, ParserProperties::None),
            VanillaArgument::GameMode(_) => (parser::GAMEMODE, ParserProperties::None),
            VanillaArgument::ResourceOrTag(argument) => {
                (parser::RESOURCE_OR_TAG, registry(argument.registry))
            }
            VanillaArgument::BlockPos(_) => (parser::BLOCK_POS, ParserProperties::None),
            VanillaArgument::ColumnPos(_) => (parser::COLUMN_POS, ParserProperties::None),
            VanillaArgument::BlockState(_) => (parser::BLOCK_STATE, ParserProperties::None),
            VanillaArgument::Swizzle(_) => (parser::SWIZZLE, ParserProperties::None),
            VanillaArgument::Heightmap(_) => (parser::HEIGHTMAP, ParserProperties::None),
            VanillaArgument::BlockPredicate(_) => (parser::BLOCK_PREDICATE, ParserProperties::None),
            VanillaArgument::Time(argument) => (
                parser::TIME,
                ParserProperties::Time(NumberRange {
                    min: (argument.min != i32::MIN).then_some(argument.min),
                    max: (argument.max != i32::MAX).then_some(argument.max),
                }),
            ),
            VanillaArgument::Resource(argument) => (parser::RESOURCE, registry(argument.registry)),
            VanillaArgument::TimeMarker(_) => (parser::RESOURCE_LOCATION, ParserProperties::None),
            VanillaArgument::Timeline(_) => (
                parser::RESOURCE,
                registry(TimelineArgument::RESOURCE.registry),
            ),
            VanillaArgument::PlayerName(_) => (parser::WORD, ParserProperties::None),
            VanillaArgument::NbtCompound(_) => (parser::NBT_COMPOUND_TAG, ParserProperties::None),
            VanillaArgument::NbtPath(_) => (parser::NBT_PATH, ParserProperties::None),
            VanillaArgument::Loot(argument) => {
                let key = match argument.kind {
                    LootKind::Table => parser::LOOT_TABLE,
                    LootKind::Predicate => parser::LOOT_PREDICATE,
                    LootKind::Modifier => parser::LOOT_MODIFIER,
                };
                let id = i32::from(argument.key_set.id().number());
                (key, ParserProperties::ContextKeySet(VarInt(id)))
            }
        };
        Ok(ArgumentParser {
            id: parser_id(key)?,
            properties,
        })
    }
}

pub trait VanillaLookup: Lookup + BlockLookup + TimeLookup {}

impl<T: Lookup + BlockLookup + TimeLookup> VanillaLookup for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::collections::BTreeMap;

    const ITEM: ResourceLocation<'static> = mcrs_minecraft_resource::rl!("minecraft:item");

    #[test]
    fn a_player_name_is_a_word_that_the_server_suggests() {
        let argument = VanillaArgument::from(PlayerNameArgument::Banned);

        assert_eq!(
            argument.suggestion_type(),
            Some(SuggestionType::Key(ASK_SERVER))
        );
        let wire = argument.wire().unwrap();
        assert_eq!(wire.id, parser_id(parser::WORD).unwrap());
        assert_eq!(wire.properties, ParserProperties::None);
    }

    #[derive(Deserialize)]
    struct Registries {
        #[serde(rename = "minecraft:command_argument_type")]
        command_argument_type: Registry,
    }

    #[derive(Deserialize)]
    struct Registry {
        entries: BTreeMap<String, Entry>,
    }

    #[derive(Deserialize)]
    struct Entry {
        protocol_id: i32,
    }

    fn reported() -> BTreeMap<String, i32> {
        let path = concat!(
            env!("MCRS_WORKSPACE_ROOT"),
            "/assets/mcrs/reports/registries.json"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let registries: Registries = serde_json::from_str(&text).unwrap();
        registries
            .command_argument_type
            .entries
            .into_iter()
            .map(|(name, entry)| (name, entry.protocol_id))
            .collect()
    }

    #[test]
    fn the_parser_ids_are_the_protocol_ids_of_the_reported_registry() {
        let reported = reported();
        assert_eq!(parser::ENTRIES.len(), reported.len());
        for (index, entry) in parser::ENTRIES.iter().enumerate() {
            assert_eq!(
                reported.get(&entry.to_string()).copied(),
                i32::try_from(index).ok(),
                "{entry}"
            );
        }
    }

    #[test]
    fn a_loot_argument_keeps_its_kind_and_key_set_on_the_wire() {
        let reported = reported();
        for (kind, key_set, name) in [
            (
                LootKind::Table,
                ContextKeySet::Chest,
                "minecraft:loot_table",
            ),
            (
                LootKind::Predicate,
                ContextKeySet::CommandPredicate,
                "minecraft:loot_predicate",
            ),
            (
                LootKind::Modifier,
                ContextKeySet::CommandModifier,
                "minecraft:loot_modifier",
            ),
        ] {
            let argument: VanillaArgument = LootArgument { kind, key_set }.into();
            let wire = argument.wire().unwrap();
            assert_eq!(Some(&wire.id.0), reported.get(name), "{name}");
            assert_eq!(
                wire.properties,
                ParserProperties::ContextKeySet(VarInt(i32::from(key_set.id().number())))
            );
            assert_eq!(VanillaArgument::from_wire(&wire, |_| None), Some(argument));
        }
    }

    #[test]
    fn every_argument_the_server_sends_reads_back_as_itself() {
        let reported = reported();
        let mut arguments: Vec<(VanillaArgument, &str)> = vec![
            (BoolArgument.into(), "minecraft:bool"),
            (
                IntegerArgument {
                    min: 0,
                    max: IntegerArgument::ANY.max,
                }
                .into(),
                "minecraft:integer",
            ),
            (
                LongArgument {
                    min: LongArgument::ANY.min,
                    max: 7,
                }
                .into(),
                "minecraft:long",
            ),
            (
                FloatArgument {
                    min: -1.5,
                    max: 2.5,
                }
                .into(),
                "minecraft:float",
            ),
            (DoubleArgument::ANY.into(), "minecraft:double"),
            (StringArgument::Word.into(), "minecraft:word"),
            (StringArgument::Phrase.into(), "minecraft:quoted_string"),
            (StringArgument::Greedy.into(), "minecraft:greedy_string"),
            (
                EntityArgument {
                    single: true,
                    players_only: false,
                }
                .into(),
                "minecraft:entity",
            ),
            (
                ResourceOrTagArgument { registry: ITEM }.into(),
                "minecraft:resource_or_tag",
            ),
            (
                ResourceArgument { registry: ITEM }.into(),
                "minecraft:resource",
            ),
            (
                TimeArgument {
                    min: 1,
                    max: i32::MAX,
                }
                .into(),
                "minecraft:time",
            ),
            (
                TimeArgument {
                    min: i32::MIN,
                    max: i32::MAX,
                }
                .into(),
                "minecraft:time",
            ),
            (Vec2Argument::CENTERED.into(), "minecraft:vec2"),
            (Vec2Argument::EXACT.into(), "minecraft:vec2"),
            (Vec3Argument::CENTERED.into(), "minecraft:vec3"),
            (Vec3Argument::EXACT.into(), "minecraft:vec3"),
        ];
        let unit_names = [
            "minecraft:rotation",
            "minecraft:resource_location",
            "minecraft:entity_anchor",
            "minecraft:dimension",
            "minecraft:gamemode",
            "minecraft:block_pos",
            "minecraft:column_pos",
            "minecraft:block_state",
            "minecraft:swizzle",
            "minecraft:heightmap",
            "minecraft:block_predicate",
            "minecraft:nbt_compound_tag",
            "minecraft:nbt_path",
        ];
        arguments.extend(UNIT_ARGUMENTS.into_iter().zip(unit_names));
        for (argument, name) in arguments {
            let wire = argument.wire().expect("every vanilla parser has an id");
            assert_eq!(Some(&wire.id.0), reported.get(name), "{name}");
            let read = VanillaArgument::from_wire(&wire, |name| (name == ITEM).then_some(ITEM));
            assert_eq!(read, Some(argument));
        }
    }
}

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_math::IVec3;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::{ResourceOrTag, ResourceOrTagArgument};
use mcrs_minecraft_command_context::Invocation;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{Call, CommandOutput, Feedback, Input};
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig};
use mcrs_minecraft_keys::POINT_OF_INTEREST_TYPE;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_text::{ClickEvent, Color, HoverEvent, Style, Text};
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt};
use mcrs_minecraft_worldgen_key::registry_keys::BIOME;
use mcrs_minecraft_worldgen_key::registry_keys::STRUCTURE;
use mcrs_minecraft_worldgen_seed_map::{SeedMap, nearest_biome};
use mcrs_minecraft_worldgen_structure::frozen::StructureId;

pub struct LocateCommandPlugin;

impl Plugin for LocateCommandPlugin {
    fn build(&self, app: &mut App) {
        add(app);
    }
}

struct Wanted<'a>(ResourceOrTag<'a>);

impl Input for Wanted<'_> {
    type At<'a> = Wanted<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("locate", |locate| {
        let mut locate = locate.requires(CommandLevel::Gamemasters);
        locate
            .literal("structure")
            .arg(
                "structure",
                ResourceOrTagArgument {
                    registry: STRUCTURE.location(),
                },
            )
            .runs_with(locate_structure, |(value,), _| Wanted(value));
        locate
            .literal("biome")
            .arg(
                "biome",
                ResourceOrTagArgument {
                    registry: BIOME.location(),
                },
            )
            .runs_with(locate_biome, |(value,), _| Wanted(value));
        locate
            .literal("poi")
            .arg(
                "poi",
                ResourceOrTagArgument {
                    registry: POINT_OF_INTEREST_TYPE,
                },
            )
            .runs_with(locate_poi, |(value,), _| Wanted(value));
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Distance {
    Horizontal,
    Spatial,
}

fn found(
    key: &'static str,
    value: ResourceOrTag<'_>,
    entry: &str,
    at: IVec3,
    origin: IVec3,
    distance: Distance,
) -> (Text, i32) {
    let name = match value {
        ResourceOrTag::Entry(_) => value.to_string(),
        ResourceOrTag::Tag(_) => format!("{value} ({entry})"),
    };
    let offset = (at - origin).as_i64vec3();
    let square = |component: i64| component.unsigned_abs().pow(2);
    let vertical = match distance {
        Distance::Horizontal => 0,
        Distance::Spatial => square(offset.y),
    };
    let squared = square(offset.x) + square(offset.z) + vertical;
    let length = i32::try_from(squared.isqrt()).unwrap_or(i32::MAX);
    let y = match distance {
        Distance::Horizontal => "~".to_owned(),
        Distance::Spatial => at.y.to_string(),
    };
    let coordinates = Text::translate(
        "chat.square_brackets",
        vec![Text::translate(
            "chat.coordinates",
            vec![
                Text::plain(at.x.to_string()),
                Text::plain(y.clone()),
                Text::plain(at.z.to_string()),
            ],
        )],
    )
    .styled(
        Style::new()
            .color(Color::GREEN)
            .click(ClickEvent::SuggestCommand {
                command: format!("/tp @s {} {y} {}", at.x, at.z).into(),
            })
            .hover(HoverEvent::ShowText {
                value: Text::translate("chat.coordinates.tooltip", vec![]),
            }),
    );
    let message = Text::translate(
        key,
        vec![
            Text::plain(name),
            coordinates,
            Text::plain(length.to_string()),
        ],
    );
    (message, length)
}

fn not_found(key: &'static str, value: ResourceOrTag<'_>) -> CommandFailure {
    CommandFailure::translate(key, vec![value.to_string().into()])
}

fn structure(
    seed_map: Option<&SeedMap>,
    context: &VanillaContext,
    value: ResourceOrTag<'_>,
    origin: IVec3,
) -> Result<(Text, i32), CommandFailure> {
    let not_found = || not_found("commands.locate.structure.not_found", value);
    let index = seed_map.map(SeedMap::index);
    let id_of = |name: &ResourceLocationBuf| index?.structure_named(name);
    let lookup = context.lookup().registry_lookup();
    let structures: Vec<StructureId> = lookup
        .ids(STRUCTURE.location(), value)
        .ok_or_else(not_found)?
        .as_slice()
        .iter()
        .filter_map(|&id| id_of(lookup.name(STRUCTURE.location(), id)?))
        .collect();
    let Some(index) = index else {
        return Err(not_found());
    };
    let (at, structure) = index.locate(origin, &structures).ok_or_else(not_found)?;
    let entry = index
        .structure(structure)
        .map_or_else(String::new, |structure| structure.id.to_string());
    Ok(found(
        "commands.locate.structure.success",
        value,
        &entry,
        at,
        origin,
        Distance::Horizontal,
    ))
}

fn origin(invocation: &Invocation) -> IVec3 {
    invocation.source.position.floor().as_ivec3()
}

fn locate_structure(
    call: Call<Wanted>,
    context: VanillaContext,
    seed_map: Option<Res<SeedMap>>,
    mut feedback: CommandOutput,
) -> CommandResult {
    let Wanted(value) = call.input;
    let origin = origin(call.invocation);
    let (message, distance) = structure(seed_map.as_deref(), &context, value, origin)?;
    feedback.success(call.invocation, message, Feedback::Source);
    Ok(distance)
}

fn locate_biome(
    call: Call<Wanted>,
    context: VanillaContext,
    seed_map: Option<Res<SeedMap>>,
    dimension: Query<&DimensionTypeConfig, With<Dimension>>,
    mut feedback: CommandOutput,
) -> CommandResult {
    let Wanted(value) = call.input;
    let origin = origin(call.invocation);
    let not_found = || not_found("commands.locate.biome.not_found", value);
    let wanted = context
        .lookup()
        .registry_lookup()
        .ids(BIOME.location(), value)
        .ok_or_else(not_found)?;
    let index = seed_map
        .as_deref()
        .map(SeedMap::index)
        .ok_or_else(not_found)?;
    let config = dimension.iter().next().ok_or_else(not_found)?;
    let height = i32::try_from(config.height).unwrap_or(i32::MAX);
    let (at, biome) = nearest_biome(
        index.noise_biomes(),
        wanted.as_slice(),
        origin,
        config.min_y,
        height,
    )
    .ok_or_else(not_found)?;
    let entry = context
        .lookup()
        .registry_lookup()
        .name(BIOME.location(), biome)
        .map_or_else(String::new, ToString::to_string);
    let (message, distance) = found(
        "commands.locate.biome.success",
        value,
        &entry,
        at,
        origin,
        Distance::Spatial,
    );
    feedback.success(call.invocation, message, Feedback::Source);
    Ok(distance)
}

fn locate_poi(call: Call<Wanted>) -> CommandResult {
    let Wanted(value) = call.input;
    Err(not_found("commands.locate.poi.not_found", value))
}

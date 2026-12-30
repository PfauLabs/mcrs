use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{EntityCommands, Query, Res, Single};
use bevy_log::info;
use glam::DVec3;
use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceLocationArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, CommandTargets, Invocation};
use mcrs_minecraft_command_effects::{Call, CommandAnswer, Feedback, Input};
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension as DimensionWorld};
use mcrs_minecraft_engine_dimensions::{
    DimensionAnswer, DimensionStorage, DimensionTemplate, Dimensions, OpenAtStart,
};
use mcrs_minecraft_engine_entity::{
    ChangeDimensionRequest, DimensionChangeCause, Player, Transform,
};
use mcrs_minecraft_engine_generation::GeneratorAppExt;
use mcrs_minecraft_engine_session::{DimPlayerIndex, PlayerSession};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::{CurrentRegistries, Registries, ResolveError, Resolver};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_save::Autosave;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, NoiseChunkGenerator};
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_world_preset::world_preset_keys::NORMAL;

use crate::sky_island::{SkyIsland, TOP};
use crate::void_world::VoidWorld;

pub(crate) struct DimensionsPlugin;

impl Plugin for DimensionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_generator::<SkyIsland>();
        app.add_generator::<VoidWorld>();
        // The dimensions run in worlds of their own, so each of them watches its own players.
        app.add_dimension_plugin(|app: &mut App| {
            app.add_observer(close_empty_island);
        });

        app.add_command("island", |island| {
            island.runs(visit_island);
        });
        app.add_command("dimensions", |mut dimensions| {
            for (name, action) in ACTIONS {
                dimensions
                    .literal(name)
                    .requires(CommandLevel::Gamemasters)
                    .arg("dimension", ResourceLocationArgument)
                    .runs_with(change_dimension, move |(key,), _| Change { action, key });
            }
        });
    }
}

/// The player who enters when the island is open.
#[derive(Component)]
struct Visitor(PlayerSession);

fn failure(text: &str) -> CommandFailure {
    CommandFailure(text.to_owned().into_text())
}

fn visit_island(
    call: Call,
    targets: Res<CommandTargets>,
    mut dimensions: Dimensions,
) -> CommandResult {
    let player = call
        .invocation
        .source
        .player
        .ok_or_else(|| failure("Only a player can do this"))?;
    let uuid = targets
        .players
        .get(player)
        .ok_or_else(CommandFailure::failed)?
        .uuid;
    let key = ResourceLocationBuf::new("example", &format!("island/{uuid}"))
        .map_err(|_| CommandFailure::failed())?;
    dimensions
        .open_or_create(
            ResourceKeyBuf::from_location(key),
            DimensionTemplate::new(SkyIsland::of_radius(12)),
        )
        .insert((Visitor(player), AskedBy(call.invocation.clone())))
        .observe(enter_island)
        .observe(tell_answer);
    Ok(1)
}

fn enter_island(
    answer: On<DimensionAnswer>,
    visitors: Query<&Visitor>,
    players: Res<DimPlayerIndex>,
    mut changes: MessageWriter<ChangeDimensionRequest>,
) {
    if answer.result.is_err() {
        return;
    }
    // The player can leave this dimension before the answer comes.
    let player = visitors
        .get(answer.request)
        .ok()
        .and_then(|visitor| players.0.get(&visitor.0));
    if let Some(&player) = player {
        changes.write(ChangeDimensionRequest {
            player,
            to: answer.key.clone(),
            transform: Transform {
                translation: DVec3::new(0.5, f64::from(TOP) + 1.0, 0.5),
                ..Transform::IDENTITY
            },
            cause: DimensionChangeCause::Travel,
        });
    }
}

/// Closes the island of a player when its last player leaves. `/island` opens it again.
fn close_empty_island(
    left: On<Remove<Player>>,
    players: Query<Entity, With<Player>>,
    key: Single<&ResourceKeyBuf<Dimension>, With<DimensionWorld>>,
    mut dimensions: Dimensions,
) {
    let of_a_player = key.namespace() == "example" && key.path().starts_with("island/");
    // The player who leaves is still in the query.
    let last = players.iter().all(|player| player == left.entity);
    if of_a_player && last {
        dimensions.close(key.clone()).observe(log_refusal);
    }
}

/// A closed island drops its own requests, so only a refusal comes back. `PlayersInside` means that
/// a player is on the way in: the island then closes when that player leaves.
fn log_refusal(answer: On<DimensionAnswer>) {
    if let Err(error) = &answer.result {
        info!("{} stays open: {error}", answer.key);
    }
}

#[derive(Clone, Copy)]
enum Action {
    CreateIsland,
    CreateArena,
    CreateVoid,
    CreateResource,
    CreateSeeded,
    Open,
    Save,
    Evict,
    Close,
    Delete,
    SetAutosave(Autosave),
    SetOpenAtStart(OpenAtStart),
}

const ACTIONS: [(&str, Action); 14] = [
    ("create_island", Action::CreateIsland),
    ("create_arena", Action::CreateArena),
    ("create_void", Action::CreateVoid),
    ("create_resource", Action::CreateResource),
    ("create_seeded", Action::CreateSeeded),
    ("open", Action::Open),
    ("save", Action::Save),
    ("evict", Action::Evict),
    ("close", Action::Close),
    ("delete", Action::Delete),
    ("autosave_on", Action::SetAutosave(Autosave::On)),
    ("autosave_off", Action::SetAutosave(Autosave::Off)),
    ("start_on", Action::SetOpenAtStart(OpenAtStart::Yes)),
    ("start_off", Action::SetOpenAtStart(OpenAtStart::No)),
];

struct Change<'a> {
    action: Action,
    key: ResourceLocation<'a>,
}

impl Input for Change<'_> {
    type At<'a> = Change<'a>;
}

fn change_dimension(
    call: Call<Change>,
    registries: Res<CurrentRegistries>,
    mut dimensions: Dimensions,
) -> CommandResult {
    let key = ResourceKeyBuf::from_location(call.input.key.to_buf());
    let mut request = order(&mut dimensions, &registries, call.input.action, key)?;
    request
        .insert(AskedBy(call.invocation.clone()))
        .observe(tell_answer);
    Ok(1)
}

fn order<'a>(
    dimensions: &'a mut Dimensions,
    registries: &Registries,
    action: Action,
    key: ResourceKeyBuf<Dimension>,
) -> Result<EntityCommands<'a>, CommandFailure> {
    Ok(match action {
        Action::CreateIsland => dimensions.create(
            key,
            DimensionTemplate {
                open_at_start: OpenAtStart::Yes,
                ..DimensionTemplate::new(SkyIsland::of_radius(24))
            },
        ),
        // Nothing of an arena stays after it closes.
        Action::CreateArena => dimensions.create(
            key,
            DimensionTemplate {
                structures: Some(StructureGeneration::Off),
                storage: DimensionStorage::Memory,
                ..DimensionTemplate::new(SkyIsland::of_radius(32))
            },
        ),
        Action::CreateVoid => dimensions.create(key, DimensionTemplate::new(VoidWorld {})),
        // The overworld of the default preset with a seed of its own.
        Action::CreateResource => {
            let template = dimensions
                .template(NORMAL, &OVERWORLD.to_buf())
                .map_err(|error| failure(&error.to_string()))?;
            dimensions.create(
                key,
                DimensionTemplate {
                    seed: Some(WorldSeed(42)),
                    ..template
                },
            )
        }
        // The same terrain rules with no preset: the plugin names each part of the generator.
        Action::CreateSeeded => {
            let generator =
                noise_overworld(registries).map_err(|error| failure(&error.to_string()))?;
            dimensions.create(
                key,
                DimensionTemplate {
                    seed: Some(WorldSeed(1234)),
                    ..DimensionTemplate::from_generator(generator)
                },
            )
        }
        Action::Open => dimensions.open(key),
        Action::Save => dimensions.save(key),
        Action::Evict => dimensions.evict(key),
        Action::Close => dimensions.close(key),
        Action::Delete => dimensions.delete(key),
        Action::SetAutosave(autosave) => dimensions.set_autosave(key, autosave),
        Action::SetOpenAtStart(open_at_start) => dimensions.set_open_at_start(key, open_at_start),
    })
}

/// The biomes and the noise settings of the vanilla overworld.
fn noise_overworld(registries: &Registries) -> Result<ChunkGenerator, ResolveError> {
    let overworld = OVERWORLD.location();
    Ok(ChunkGenerator::Noise(NoiseChunkGenerator {
        biome_source: BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(
            registries.id(&ResourceKeyBuf::from_location(overworld.to_buf()))?,
        )),
        settings: registries.id(&ResourceKeyBuf::from_location(overworld.to_buf()))?,
    }))
}

/// The command that made a request.
#[derive(Component)]
struct AskedBy(Invocation);

fn tell_answer(answer: On<DimensionAnswer>, asked: Query<&AskedBy>, mut reply: CommandAnswer) {
    let Ok(AskedBy(invocation)) = asked.get(answer.request) else {
        return;
    };
    match &answer.result {
        Ok(outcome) => {
            let message = format!("{}: {outcome:?}", answer.key).into_text();
            reply.success(invocation, message, Feedback::Source);
        }
        Err(error) => reply.fail(invocation, failure(&format!("{}: {error}", answer.key))),
    }
}

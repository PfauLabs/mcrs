use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_app::{App, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::lifetimeless::SQuery;
use bevy_ecs::system::{Commands, Query, Res, ResMut};
use glam::{DVec3, IVec3};
use mcrs_command_reader::{StringArgument, StringValue};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::PlayerNameArgument;
use mcrs_minecraft_command_context::{
    CommandFailure, CommandResult, CommandTargets, Invocation, Load, Loading, Loads, NotLoaded,
};
use mcrs_minecraft_command_effects::{
    AppCommandsExt, Ask, Call, CommandOutput, CustomArgument, EffectQueue, Feedback, Input,
    PlayerChangeError, Refusal, SuggestionChoice, Token, TypeNode, Worlds,
};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_player_flow::DimensionChangeError;
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

pub(crate) type Places = BTreeMap<String, DVec3>;

/// Reads one `name x y z` line for each place.
pub(crate) fn parse_places(text: &str) -> Result<Places, String> {
    text.lines()
        .map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next();
            let numbers: Vec<f64> = words.filter_map(|word| word.parse().ok()).collect();
            match (name, numbers.as_slice()) {
                (Some(name), &[x, y, z]) if numbers.iter().all(|number| number.is_finite()) => {
                    Ok((name.to_owned(), DVec3::new(x, y, z)))
                }
                _ => Err(format!("not a place: {line:?}")),
            }
        })
        .collect()
}

fn format_places(places: &Places) -> String {
    let mut text = String::new();
    for (name, at) in places {
        // A write into a `String` cannot fail.
        let _ = writeln!(text, "{name} {} {} {}", at.x, at.y, at.z);
    }
    text
}

pub(crate) struct HomesPlugin {
    pub(crate) homes: PathBuf,
    pub(crate) warps: Places,
}

impl Plugin for HomesPlugin {
    fn build(&self, app: &mut App) {
        let store = HomeStore(self.homes.clone());
        // The commands run in the dimension worlds, so each of them gets the store.
        app.add_dimension_plugin(move |app: &mut App| {
            app.insert_resource(store.clone());
        });
        app.add_command_effect(move_player);

        app.add_command("home", |home| {
            home.alias("h")
                .arg("player", PlayerNameArgument::Online)
                .arg("name", StringArgument::Word)
                .suggests_with(home_names, |(player,), _| player)
                .runs_with(go_home, |(player, name), _| HomeOf { player, name });
        });
        app.add_command("sethome", |mut set| {
            set.arg("name", StringArgument::Word)
                .runs_with(set_home, |(name,), _| name);
        });
        let warps = WarpArgument(self.warps.clone());
        app.add_command("warp", |mut warp| {
            warp.arg("name", warps).runs_with(go_to, |(at,), _| at);
        });
        app.add_command("arena", |mut arena| {
            arena
                .literal("create")
                .requires(CommandLevel::Gamemasters)
                .arg("name", StringArgument::Word)
                .runs_with(create_arena, |(name,), _| name);
            arena
                .literal("visit")
                .arg("arena", ArenaArgument)
                .runs_with(go_to, |(at,), _| at);
        });
    }
}

#[derive(Resource, Clone)]
struct HomeStore(PathBuf);

impl HomeStore {
    // A UUID is safe in a file name. A name that a player typed is not.
    fn file(&self, player: Uuid) -> PathBuf {
        self.0.join(format!("{player}.txt"))
    }
}

struct Homes(Places);

impl Load for Homes {
    type Key = Uuid;
    type Store = HomeStore;

    fn keep(_: &HomeStore) -> Duration {
        Duration::from_secs(30)
    }

    fn load(store: &HomeStore, player: Uuid) -> Loading<Self> {
        let file = store.file(player);
        Loading::new(async move { read_places(&file).await.map(Self) })
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct NewHome {
    player: Uuid,
    name: String,
    block: IVec3,
}

/// The answer of a write. A command waits for it as it waits for a read, so the tick has no file
/// access.
struct Saved;

impl Load for Saved {
    type Key = NewHome;
    type Store = HomeStore;

    fn keep(_: &HomeStore) -> Duration {
        Duration::ZERO
    }

    fn load(store: &HomeStore, home: NewHome) -> Loading<Self> {
        let file = store.file(home.player);
        Loading::new(async move {
            let mut places = read_places(&file).await?;
            let at = home.block.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
            places.insert(home.name, at);
            write_places(&file, &places)
                .await
                .map_err(|error| error.to_string())?;
            Ok::<_, String>(Self)
        })
    }
}

async fn read_places(file: &Path) -> Result<Places, String> {
    match async_fs::read_to_string(file).await {
        Ok(text) => parse_places(&text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Places::new()),
        Err(error) => Err(error.to_string()),
    }
}

// The rename keeps a reader from a half of the file.
async fn write_places(file: &Path, places: &Places) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        async_fs::create_dir_all(folder).await?;
    }
    let new = file.with_extension("new");
    async_fs::write(&new, format_places(places)).await?;
    async_fs::rename(&new, file).await
}

fn failure(text: &str) -> CommandFailure {
    CommandFailure(text.to_owned().into_text())
}

fn player_of(invocation: &Invocation) -> Result<PlayerSession, CommandFailure> {
    invocation
        .source
        .player
        .ok_or_else(|| failure("Only a player can do this"))
}

fn home_names(
    mut ask: Ask<StringValue>,
    targets: Res<CommandTargets>,
    mut homes: Loads<Homes>,
) -> Result<(), NotLoaded> {
    let Some(player) = targets.players.named(&ask.input.to_str()) else {
        return Ok(());
    };
    for (name, at) in &homes.get(player.uuid)?.0 {
        ask.suggest_with(name, || format!("{:.0} {:.0} {:.0}", at.x, at.y, at.z));
    }
    Ok(())
}

struct HomeOf<'a> {
    player: StringValue<'a>,
    name: StringValue<'a>,
}

impl Input for HomeOf<'_> {
    type At<'a> = HomeOf<'a>;
}

fn go_home(
    call: Call<HomeOf>,
    targets: Res<CommandTargets>,
    mut homes: Loads<Homes>,
    mut moves: ResMut<EffectQueue<Move>>,
    mut output: CommandOutput,
) -> CommandResult {
    let HomeOf {
        player: owner,
        name,
    } = call.input;
    let player = player_of(call.invocation)?;
    let owner = targets
        .players
        .named(&owner.to_str())
        .ok_or_else(|| failure("That player is not online"))?;
    let to = *homes
        .get(owner.uuid)?
        .0
        .get(&*name.to_str())
        .ok_or_else(|| failure("There is no home with that name"))?;
    output.effect(&mut moves, Move { player, to });
    Ok(1)
}

fn set_home(
    call: Call<StringValue>,
    targets: Res<CommandTargets>,
    mut saves: Loads<Saved>,
    homes: Loads<Homes>,
    mut output: CommandOutput,
) -> CommandResult {
    let player = player_of(call.invocation)?;
    let player = targets
        .players
        .get(player)
        .ok_or_else(CommandFailure::failed)?
        .uuid;
    let name = call.input.to_str();
    let home = NewHome {
        player,
        name: name.clone().into_owned(),
        block: call.invocation.source.position.floor().as_ivec3(),
    };
    saves.get(home)?;
    homes.forget([player]);
    let message = format!("Home {name} is set").into_text();
    output.success(call.invocation, message, Feedback::Source);
    Ok(1)
}

#[derive(Clone, PartialEq)]
struct WarpArgument(Places);

impl CustomArgument for WarpArgument {
    type Native = StringArgument;
    type Value<'a> = DVec3;
    type Param = ();

    fn native(&self) -> StringArgument {
        StringArgument::Word
    }

    fn read(&self, token: Token<'_, StringArgument>, (): ()) -> Result<DVec3, Refusal> {
        let found = self.0.get(token.text());
        found
            .copied()
            .ok_or_else(|| Refusal::at(0, format!("there is no warp '{}'", token.text())))
    }

    fn suggest(&self, node: TypeNode<'_>) -> SuggestionChoice {
        node.suggests_strings(self.0.keys())
    }
}

/// An arena of this dimension world.
#[derive(Component)]
struct Arena {
    name: String,
    at: DVec3,
}

#[derive(Clone, PartialEq)]
struct ArenaArgument;

impl CustomArgument for ArenaArgument {
    type Native = StringArgument;
    type Value<'a> = DVec3;
    type Param = SQuery<&'static Arena>;

    fn native(&self) -> StringArgument {
        StringArgument::Word
    }

    fn read(
        &self,
        token: Token<'_, StringArgument>,
        arenas: Query<&Arena>,
    ) -> Result<DVec3, Refusal> {
        let found = arenas
            .iter()
            .find(|arena| token.value == arena.name.as_str());
        found
            .map(|arena| arena.at)
            .ok_or_else(|| Refusal::at(0, format!("there is no arena '{}'", token.text())))
    }

    fn suggest(&self, node: TypeNode<'_>) -> SuggestionChoice {
        node.suggests(arena_names)
    }
}

fn arena_names(mut ask: Ask, arenas: Query<&Arena>) {
    ask.suggest_all(arenas.iter().map(|arena| &arena.name));
}

fn create_arena(
    call: Call<StringValue>,
    mut arenas: Query<&mut Arena>,
    mut commands: Commands,
    mut output: CommandOutput,
) -> CommandResult {
    let name = call.input.to_str();
    let at = call.invocation.source.position;
    match arenas.iter_mut().find(|arena| arena.name == name) {
        Some(arena) => {
            arena.map_unchanged(|arena| &mut arena.at).set_if_neq(at);
        }
        None => {
            commands.spawn(Arena {
                name: name.clone().into_owned(),
                at,
            });
        }
    }
    let message = format!("Arena {name} is here").into_text();
    output.success(call.invocation, message, Feedback::SourceAndOperators);
    Ok(1)
}

struct Move {
    player: PlayerSession,
    to: DVec3,
}

// A handler runs in the world of one dimension, so a move is an effect that the host applies.
fn move_player(worlds: &mut Worlds<'_>, Move { player, to }: Move) {
    let Some(entry) = worlds.targets().players.get(player) else {
        return;
    };
    let dimension = entry.dimension;
    let transform = Transform {
        translation: to,
        ..entry.transform
    };
    match worlds.teleport(player, dimension, Arrival::absolute(transform)) {
        Ok(_) => {}
        Err(error @ PlayerChangeError::Change(DimensionChangeError::Cancelled)) => {
            bevy_log::debug!("a player did not move: {error}");
        }
        Err(error) => bevy_log::warn!("a player did not move: {error}"),
    }
}

fn go_to(
    call: Call<DVec3>,
    mut moves: ResMut<EffectQueue<Move>>,
    mut output: CommandOutput,
) -> CommandResult {
    let player = player_of(call.invocation)?;
    let to = call.input;
    output.effect(&mut moves, Move { player, to });
    Ok(1)
}

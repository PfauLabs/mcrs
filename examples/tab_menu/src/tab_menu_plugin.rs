use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::children;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::{Has, With};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::run_once;
use bevy_ecs::system::{Commands, Local, Populated, Query, Res};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, CommandTargets, Invocation};
use mcrs_minecraft_command_effects::{Call, CommandOutput, Feedback};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_shared::{Hidden, Sees};
use mcrs_minecraft_engine_tab_list::{
    DefaultTabList, OnlyFor, TabColumn, TabFooter, TabHeader, TabList, TabOrder, TabPlayers,
    TabPrefix, TabText, ViewsList,
};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_text::{NamedColor, Style, Text};
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

const SECOND: u32 = 20;

/// Owns the tab list of the server and the commands that change it.
pub(crate) struct TabMenuPlugin;

impl Plugin for TabMenuPlugin {
    fn build(&self, app: &mut App) {
        // A list and its viewers are entities of a dimension world, so the systems run there.
        app.add_dimension_plugin(|app: &mut App| {
            app.add_observer(add_clock).add_systems(
                FixedUpdate,
                (
                    spawn_lists.run_if(run_once),
                    count_seconds.run_if(a_second_passed),
                )
                    .in_set(TickSet::Simulate),
            );
        });

        app.add_command("arena", |command| {
            command.runs(toggle_arena);
        });
        app.add_command("vanish", |command| {
            command.runs(toggle_vanish);
        });
        app.add_command("staff", |command| {
            command.runs(toggle_staff);
        });
    }
}

/// The column of the default list that gets one clock for each viewer.
#[derive(Component)]
struct InfoColumn;

/// The list that `/arena` shows.
#[derive(Component)]
struct ArenaList;

/// The seconds that the viewer of this row is in the dimension.
#[derive(Component, Default)]
struct OnlineSeconds(u32);

/// Why a player is hidden. Only a viewer with `Sees(Vanish)` still knows of that player.
#[derive(Default)]
struct Vanish;

fn heading(text: &str) -> TabText {
    TabText(Text::plain(text.to_owned()).styled(Style::new().color(NamedColor::Yellow)))
}

// The children of a list, in order, are its rows from top to bottom. A column holds its own.
fn spawn_lists(mut commands: Commands) {
    commands.spawn((
        TabList,
        DefaultTabList,
        TabHeader(Text::plain("Tab menu").styled(Style::new().color(NamedColor::Gold))),
        TabFooter(Text::plain("/arena  /vanish  /staff")),
        children![
            (TabColumn, InfoColumn, children![heading("You")]),
            (
                TabColumn,
                children![heading("This world"), TabPlayers::Dimension]
            ),
            (
                TabColumn,
                children![heading("Everyone"), TabPlayers::Everyone]
            ),
        ],
    ));
    // No `DefaultTabList`: only a player with `ViewsList` sees this list.
    commands.spawn((
        ArenaList,
        TabList,
        TabHeader(Text::plain("Arena").styled(Style::new().color(NamedColor::Red))),
        children![heading("Fighters"), TabPlayers::Viewers],
    ));
}

// `OnlyFor` gives a row to one viewer. The despawn of the player despawns the row too.
fn add_clock(
    joined: On<Add<Player>>,
    columns: Query<Entity, With<InfoColumn>>,
    mut commands: Commands,
) {
    for column in &columns {
        commands.spawn((
            clock_text(0),
            OnlineSeconds::default(),
            OnlyFor(joined.entity),
            ChildOf(column),
        ));
    }
}

fn clock_text(seconds: u32) -> TabText {
    TabText(Text::plain(format!("Online: {seconds} s")))
}

// The attribute tells the linter of this repository that the condition fires on an event.
fn a_second_passed(mut ticks: Local<u32>) -> bool {
    *ticks = (*ticks + 1) % SECOND;
    *ticks == 0
}

fn count_seconds(mut clocks: Populated<(Entity, &mut OnlineSeconds)>, mut commands: Commands) {
    for (row, mut seconds) in &mut clocks {
        seconds.0 = seconds.0.wrapping_add(1);
        // An `insert` is the whole update: the viewer gets the new text.
        commands.entity(row).insert(clock_text(seconds.0));
    }
}

/// The entity of the player who typed the command, in this dimension world.
fn player_of(invocation: &Invocation, targets: &CommandTargets) -> Result<Entity, CommandFailure> {
    invocation
        .source
        .player
        .and_then(|session| targets.players.get(session)?.entity)
        .ok_or_else(|| CommandFailure(Text::plain("Only a player can do this")))
}

fn answer(
    output: &mut CommandOutput,
    invocation: &Invocation,
    text: &'static str,
) -> CommandResult {
    output.success(invocation, Text::plain(text), Feedback::Source);
    Ok(1)
}

fn toggle_arena(
    call: Call,
    targets: Res<CommandTargets>,
    viewers: Query<Has<ViewsList>>,
    arenas: Query<Entity, With<ArenaList>>,
    mut commands: Commands,
    mut output: CommandOutput,
) -> CommandResult {
    let player = player_of(call.invocation, &targets)?;
    // Without `ViewsList` the player sees the default list again.
    if viewers.get(player).is_ok_and(|views| views) {
        commands.entity(player).remove::<ViewsList>();
        return answer(&mut output, call.invocation, "You left the arena");
    }
    let arena = arenas.single().map_err(|_| CommandFailure::failed())?;
    commands.entity(player).insert(ViewsList(arena));
    answer(&mut output, call.invocation, "You are in the arena")
}

fn toggle_vanish(
    call: Call,
    targets: Res<CommandTargets>,
    vanished: Query<Has<Hidden<Vanish>>>,
    mut commands: Commands,
    mut output: CommandOutput,
) -> CommandResult {
    let player = player_of(call.invocation, &targets)?;
    // A plugin removes only its own reason, so another plugin can still hide the player.
    if vanished.get(player).is_ok_and(|hidden| hidden) {
        commands.entity(player).remove::<Hidden<Vanish>>();
        return answer(&mut output, call.invocation, "You are visible");
    }
    commands.entity(player).insert(Hidden(Vanish));
    answer(&mut output, call.invocation, "You vanished")
}

fn toggle_staff(
    call: Call,
    targets: Res<CommandTargets>,
    staff: Query<Has<Sees<Vanish>>>,
    mut commands: Commands,
    mut output: CommandOutput,
) -> CommandResult {
    let player = player_of(call.invocation, &targets)?;
    // The look of a rank is on the player, so each list shows it.
    if staff.get(player).is_ok_and(|sees| sees) {
        commands
            .entity(player)
            .remove::<(Sees<Vanish>, TabPrefix, TabOrder)>();
        return answer(&mut output, call.invocation, "You are not staff");
    }
    commands.entity(player).insert((
        Sees(Vanish),
        TabPrefix(Text::plain("[Staff] ").styled(Style::new().color(NamedColor::Aqua))),
        // A larger order is higher in its source.
        TabOrder(10),
    ));
    answer(&mut output, call.invocation, "You are staff")
}

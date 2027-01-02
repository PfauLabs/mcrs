use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{On, ResMut, Resource, With, World};
use bevy_math::DVec3;
use mcrs_command::Limits;
use mcrs_command_reader::IntegerArgument;
use mcrs_command_syntax::{ErrorKind, LibraryError};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::{CommandResult, CommandTargets};
use mcrs_minecraft_command_effects::{
    AppCommandsExt, Call, CommandOutput, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_command_engine::{CommandEvent, CommandLimits, CommandPlugin};
use mcrs_minecraft_command_tree::CommandNodeKind;
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget};
use mcrs_minecraft_engine_channel::OnlinePlayers;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_player_state::{EntityTeleportChange, EntityTeleported};
use mcrs_minecraft_engine_session::{PlayerSession, SessionAnchors};
use mcrs_minecraft_engine_shared::Weather;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item::{ItemHoverMap, Text};
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::frame::PacketLife;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChatCommand, ServerboundCommandSuggestion,
};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::VanillaBlocksPlugin;
use mcrs_minecraft_server::VanillaChatPlugin;
use mcrs_minecraft_vanilla_access::AccessCommandsPlugin;
use mcrs_minecraft_vanilla_chat::ChatCommandsPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaNodesExt};
use mcrs_minecraft_vanilla_server_state::{ServerStateCommandsPlugin, ServerStatePlugin};
use mcrs_minecraft_vanilla_worldgen_noise::LocateCommandPlugin;
use mcrs_minecraft_wire::{Bounded, VarInt};

use crate::support::test_item_table;
use mcrs_minecraft_block_entity::TypedBlockEntity;
use mcrs_minecraft_engine_host::{ServerStateHostPlugin, WorldClockHostPlugin};
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCommands, ClientboundGameEvent, ClientboundPlayerInfoRemove,
    ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_text::{ClickEvent, Style, TextContent, TranslateArg};
use mcrs_minecraft_wire::Decode;

use crate::host_app::{self, PlayServer};
use crate::mock_connection::drain_queue;
use crate::support::{chats, player_display_name};
use crate::world::world_server::place_block_entity;
use mcrs_minecraft_engine_bridge::{
    BridgeFrames, OutboundFlush, OutboundQueue, PendingConnections, QueuedPacket,
    SessionConnection, bridge_outbound,
};
use mcrs_minecraft_engine_column_streams::LiveColumnsPlugin;
use mcrs_minecraft_engine_connection::BridgeTelemetry;
use mcrs_minecraft_engine_edge::{Answers, deliver_answers};
use mcrs_minecraft_engine_server::runner::between_ticks;
use mcrs_minecraft_protocol::ConnectionState;

fn add_echo(app: &mut bevy_app::App, name: &str) {
    VanillaNodesExt::add_command(app, name, |echo| {
        let times = IntegerArgument {
            min: 1,
            ..IntegerArgument::ANY
        };
        echo.requires(CommandLevel::Gamemasters)
            .arg("times", times)
            .runs_with(run_echo, |(times,), _| times);
    });
}

fn run_echo(call: Call<i32>, mut feedback: CommandOutput) -> CommandResult {
    let times = call.input;
    feedback.success(
        call.invocation,
        format!("echo {times}").into(),
        Feedback::Source,
    );
    Ok(times)
}

pub(crate) const OPERATOR: Uuid = Uuid::from_u128(1);
pub(crate) const GUEST: Uuid = Uuid::from_u128(2);

pub(crate) fn start() -> PlayServer {
    with_limits(Limits::default())
}

fn with_limits(limits: Limits) -> PlayServer {
    start_in(&[("minecraft:overworld", "minecraft:overworld")], limits)
}

pub(crate) fn start_in(dimensions: &[(&str, &str)], limits: Limits) -> PlayServer {
    PlayServer::start_in(command_host(limits), dimensions, &[(OPERATOR, 2)], 0)
}

pub(crate) fn command_host(limits: Limits) -> bevy_app::App {
    command_host_on(host_app::make_host_app(), limits)
}

fn command_host_on(mut app: bevy_app::App, limits: Limits) -> bevy_app::App {
    app.insert_resource(CommandLimits(limits));
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(ServerStateCommandsPlugin);
    app.add_plugins(ChatCommandsPlugin);
    app.add_plugins(LocateCommandPlugin);
    add_echo(&mut app, "echo");
    add_echo(&mut app, "shout");
    app
}

pub(crate) fn command(server: &mut PlayServer, anchor: Entity, line: &str) -> Vec<PacketPayload> {
    server.send(
        anchor,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    )
}

pub(crate) fn command_to<R: Send + 'static>(
    server: &mut PlayServer,
    anchor: Entity,
    line: &str,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> (Vec<PacketPayload>, R) {
    let packet = ServerboundChatCommand {
        command: Bounded(line),
    };
    server.send_to(anchor, &packet, job)
}

pub(crate) fn suggest(server: &mut PlayServer, anchor: Entity, text: &str) -> Vec<String> {
    let packets = server.send(
        anchor,
        &ServerboundCommandSuggestion {
            id: VarInt(3),
            text: Bounded(text),
        },
    );
    let mut replies = replies(&packets);
    replies.pop().expect("every request gets a reply").1
}

pub(crate) fn transform(server: &mut PlayServer, anchor: Entity) -> Transform {
    let dim = server.dim;
    transform_in(server, dim, anchor)
}

pub(crate) fn transform_in(server: &mut PlayServer, dim: Entity, anchor: Entity) -> Transform {
    server.seen_in(dim, anchor).unwrap().transform
}

pub(crate) fn queue_stone_column(server: &PlayServer, column_x: i32, column_z: i32) {
    server.at_tick_start(move |world| land_stone_column(world, column_x, column_z));
}

pub(crate) fn land_stone_column(world: &mut World, column_x: i32, column_z: i32) {
    use mcrs_minecraft_chunk::{ChunkBlocks, SectionStates};
    use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig};
    use mcrs_minecraft_engine_section::{
        ColumnIndex, ColumnSections, ColumnSlot, SectionIndex, SectionStage, Ticking,
    };
    use mcrs_minecraft_heightmap::{
        MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
    };
    use mcrs_voxel::{ColumnPos, SectionPos};
    let stone = crate::support::standalone_corpus()
        .0
        .default_state("minecraft:stone")
        .unwrap();
    let (dimension, config) = world
        .query_filtered::<(Entity, &DimensionTypeConfig), With<Dimension>>()
        .single(world)
        .map(|(entity, config)| (entity, *config))
        .unwrap();
    let min_section = config.min_y >> 4;
    let mut sections = ColumnSections::new(min_section, config.section_count as usize);
    for chunk_y in min_section..min_section + config.section_count as i32 {
        let state = if chunk_y < 4 {
            stone
        } else {
            mcrs_voxel::BlockStateId::AIR
        };
        let section = world.spawn(SectionStage::Loaded).id();
        let pos = SectionPos::new(column_x, chunk_y, column_z);
        let mut index = world.get_mut::<SectionIndex>(dimension).unwrap();
        index.insert(pos, section);
        index.land(
            pos,
            section,
            ChunkBlocks::new(SectionStates::Homogeneous(state)),
            None,
            Ticking::Static,
        );
        sections.set_loaded(chunk_y, section);
    }
    let mut surface = mcrs_minecraft_chunk::ColumnHeights::new(
        core::num::NonZeroU32::new(config.height).unwrap(),
        config.min_y,
    );
    for x in 0..16 {
        for z in 0..16 {
            surface.set(x, z, 64);
        }
    }
    let column = world
        .spawn((
            sections,
            SurfaceHeightmap(surface.clone()),
            SolidHeightmap(surface.clone()),
            MotionHeightmap(surface.clone()),
            NoLeavesHeightmap(surface),
        ))
        .id();
    world.get_mut::<ColumnIndex>(dimension).unwrap().insert(
        ColumnPos::new(column_x, column_z),
        ColumnSlot { entity: column },
    );
}

pub(crate) fn sent_tree(packets: &[PacketPayload]) -> ClientboundCommands<'_> {
    let bytes = packets
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::Commands { packet, .. } => Some(packet),
            _ => None,
        })
        .expect("the player receives its tree on joining");
    let mut slice = bytes.as_ref();
    assert_eq!(
        VarInt::decode(&mut slice).unwrap().0,
        ClientboundCommands::ID
    );
    let tree = ClientboundCommands::decode(&mut slice).unwrap();
    assert!(slice.is_empty(), "the decode ends at the last byte");
    tree
}

fn root_literals(packets: &[PacketPayload]) -> Vec<String> {
    let tree = sent_tree(packets);
    let root = &tree.nodes[tree.root.0 as usize];
    root.children
        .iter()
        .filter_map(|child| match &tree.nodes[child.0 as usize].kind {
            CommandNodeKind::Literal(name) => Some(name.to_string()),
            _ => None,
        })
        .collect()
}

fn replies(packets: &[PacketPayload]) -> Vec<(i32, Vec<String>)> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::CommandSuggestions(reply) => Some((
                reply.id.0,
                reply
                    .suggestions
                    .iter()
                    .map(|suggestion| suggestion.text.to_string())
                    .collect(),
            )),
            _ => None,
        })
        .collect()
}

fn plain(messages: &[Text<Named>]) -> Vec<String> {
    messages
        .iter()
        .map(|message| mcrs_minecraft_text_flatten::plain_text(&Language::default(), message))
        .collect()
}

#[test]
fn the_command_tree_and_suggestions_follow_the_permission_of_the_player() {
    let mut server = start();
    let (op, packets) = server.join(OPERATOR, "Op");
    client_parses_the_tree(&packets);
    operator_tree_and_commands(&mut server, op, &packets);
}

fn operator_tree_and_commands(server: &mut PlayServer, op: Entity, joined: &[PacketPayload]) {
    let mut literals = root_literals(joined);
    literals.sort();
    assert_eq!(
        literals,
        [
            "attribute",
            "damage",
            "data",
            "difficulty",
            "echo",
            "effect",
            "environmentattribute",
            "execute",
            "fill",
            "forceload",
            "gamemode",
            "gamerule",
            "kill",
            "list",
            "locate",
            "me",
            "msg",
            "say",
            "shout",
            "summon",
            "teleport",
            "tell",
            "time",
            "tp",
            "w",
            "weather"
        ]
    );
    let (guest, packets) = server.join(GUEST, "Guest");
    assert_eq!(root_literals(&packets), ["me", "list", "msg", "tell", "w"]);

    assert_eq!(suggest(server, op, "/ec"), ["echo"]);
    assert!(suggest(server, guest, "/ec").is_empty());

    for (line, reply) in [("echo 3", "echo 3"), ("shout 5", "echo 5")] {
        assert_eq!(
            plain(&chats(&command(server, op, line))),
            [reply],
            "commands that share a handler type each read their own arguments: {line}"
        );
    }
    assert_eq!(
        chats(&command(server, guest, "echo 3")),
        [
            red(translated("command.unknown.command", &[])),
            error_context("", "echo 3", "echo 3")
        ]
    );
    let [too_low, context] = chats(&command(server, op, "echo 0")).try_into().unwrap();
    assert_eq!(
        too_low,
        red(Text::translate_args(
            "argument.integer.low",
            vec![
                TranslateArg::Number(Tag::Int(1)),
                TranslateArg::Number(Tag::Int(0))
            ],
        )),
        "the minimum, then the value, as numbers"
    );
    assert_eq!(context, error_context("echo ", "0", "echo 0"));
    latest_request_wins(server, op);
    overlong_requests(server, op, guest);
}

fn latest_request_wins(server: &mut PlayServer, op: Entity) {
    for (id, text) in [(1, "/g"), (2, "/ga"), (3, "/ec")] {
        server.queue(
            op,
            &ServerboundCommandSuggestion {
                id: VarInt(id),
                text: Bounded(text),
            },
        );
    }
    let packets = server.ticks(op, 2);
    assert_eq!(replies(&packets), [(3, vec!["echo".to_owned()])]);
}

fn overlong_requests(server: &mut PlayServer, op: Entity, guest: Entity) {
    let cases = [
        ("guest at the chat limit", guest, 256, true),
        ("guest past the chat limit", guest, 257, false),
        ("operator at the command block limit", op, 32_500, true),
    ];
    for (case, player, units, answered) in cases {
        let text = format!("/{}", "a".repeat(units - 1));
        let packets = server.send(
            player,
            &ServerboundCommandSuggestion {
                id: VarInt(1),
                text: Bounded(&text),
            },
        );
        assert_eq!(!replies(&packets).is_empty(), answered, "{case}");
    }
}

fn client_parses_the_tree(joined: &[PacketPayload]) {
    use mcrs_minecraft_chat_client::{ChatAbilities, CommandInput, Context, Hint, RequestIds};
    use mcrs_minecraft_command::{NoLookup, Source};
    let tree = client_tree_of(joined);
    let source = Source::new(CommandLevel::Gamemasters, &NoLookup);
    let cx = Context {
        tree: &tree,
        source: &source,
        abilities: ChatAbilities::default(),
        auto_suggest: true,
        completions: &[],
    };
    let mut input = CommandInput::default();
    let mut ids = RequestIds::default();
    let mut lines = |line: &str| -> Vec<String> {
        assert_eq!(
            input.refresh(line, line.len(), &cx, &mut ids),
            None,
            "{line}"
        );
        input
            .hints()
            .iter()
            .map(|hint| match hint {
                Hint::Usage(range) => input.usage_text(range.clone()).to_owned(),
                other => format!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(
        lines("/execute in minecraft:the_end run tp "),
        [
            "<location>",
            "<destination>",
            "<targets> (<location>|<destination>)",
        ],
        "after `run` the parse continues at the root"
    );
    assert_eq!(lines("/gamemode creative "), ["[<target>]"]);
    let line = "/execute in minecraft:the_end run tp @s ";
    assert_eq!(input.refresh(line, line.len(), &cx, &mut ids), None);
    let [Hint::Error(error)] = input.hints() else {
        panic!("{:?}", input.hints());
    };
    assert_eq!(
        (error.kind, error.position),
        (ErrorKind::Library(LibraryError::UnknownArgument), Some(39)),
        "a separator with nothing after it is trailing data, and the destination has no child"
    );
    let highlights: Vec<_> = input
        .highlights()
        .iter()
        .map(|&(span, _)| span.start..span.end)
        .collect();
    assert_eq!(
        highlights,
        [37..39, 39..40],
        "only the argument after `run` has a colour"
    );
}

pub(crate) fn error_context(before: &str, rest: &str, line: &str) -> Text<Named> {
    use mcrs_minecraft_text::Color;
    let mut context = Text::plain("");
    if !before.is_empty() {
        context = context.child(before.to_owned());
    }
    if !rest.is_empty() {
        context = context.child(
            Text::plain(rest.to_owned()).styled(Style::new().color(Color::RED).underlined()),
        );
    }
    context = context.child(
        Text::translate("command.context.here", vec![])
            .styled(Style::new().color(Color::RED).italic()),
    );
    red(context.styled(
        Style::new()
            .color(Color::GRAY)
            .click(ClickEvent::SuggestCommand {
                command: format!("/{line}").into(),
            }),
    ))
}

#[test]
fn game_mode_changes_reach_the_abilities_the_messages_and_the_player_lists() {
    let (mut server, op, nether_player) = two_dimensions(Limits::default());
    abilities_follow_the_game_event(&mut server, op);
    gamemode_reaches_every_dimension_unless_the_selector_is_world_limited(
        &mut server,
        op,
        nether_player,
    );
    a_target_that_an_earlier_stage_changed_is_not_changed_again(&mut server, op, nether_player);
    a_mode_set_before_a_dimension_change_reaches_the_own_entry(&mut server, op);
}

fn abilities_follow_the_game_event(server: &mut PlayServer, op: Entity) {
    let mut flags = Vec::new();
    for mode in ["spectator", "creative", "survival", "creative"] {
        let mut packets = command(server, op, &format!("gamemode {mode}"));
        packets.extend(server.ticks(op, 1));
        let event = packets
            .iter()
            .position(|packet| matches!(packet, PacketPayload::GameEvent(_)));
        let abilities = packets
            .iter()
            .enumerate()
            .find_map(|(at, packet)| match packet {
                PacketPayload::PlayerAbilities(abilities) => Some((at, abilities)),
                _ => None,
            });
        let (Some(event), Some((at, abilities))) = (event, abilities) else {
            panic!("{mode}: {packets:?}");
        };
        assert!(event < at, "{mode}");
        flags.push([
            abilities.invulnerable,
            abilities.flying,
            abilities.may_fly,
            abilities.instant_build,
        ]);
    }
    assert_eq!(
        flags,
        [
            [true, true, true, false],
            [true, true, true, true],
            [false; 4],
            [true, false, true, true],
        ]
    );
}

fn gamemode_reaches_every_dimension_unless_the_selector_is_world_limited(
    server: &mut PlayServer,
    op: Entity,
    nether_player: Entity,
) {
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let overworld = server.dim;
    let guest = anchor_of(server, GUEST);
    let mode = || Text::translate("gameMode.adventure", vec![]);

    command(server, op, "gamemode survival @a[distance=..5]");
    assert_eq!(mode_in(server, nether, nether_player), GameMode::Creative);
    assert_eq!(mode_in(server, overworld, guest), GameMode::Survival);

    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("gamemode adventure @a"),
        },
    );
    let packets = server.ticks_all(3);
    assert_eq!(mode_in(server, nether, nether_player), GameMode::Adventure);
    assert_eq!(
        told(&packets, server.session_of(op).unwrap()),
        [
            Text::translate("commands.gamemode.success.self", vec![mode()]),
            Text::translate(
                "commands.gamemode.success.other",
                vec![player_display_name("Guest", GUEST), mode()]
            ),
            Text::translate(
                "commands.gamemode.success.other",
                vec![player_display_name("Nether", THIRD), mode()]
            ),
        ]
    );
    assert_eq!(
        told(&packets, server.session_of(nether_player).unwrap()),
        [Text::translate("gameMode.changed", vec![mode()])]
    );
    assert!(
        packets.iter().any(|packet| matches!(packet.target, PacketTarget::SinglePlayer(target) if Some(target) == server.session_of(nether_player))
            && matches!(packet.data, PacketPayload::GameEvent(_))),
        "the player in the Nether hears of its new mode from its own dimension"
    );
}

fn a_target_that_an_earlier_stage_changed_is_not_changed_again(
    server: &mut PlayServer,
    op: Entity,
    nether_player: Entity,
) {
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    command(server, op, "gamemode survival @a");
    server.ticks_all(3);
    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("execute as @a run gamemode creative @a"),
        },
    );
    let packets = server.ticks_all(3);
    let mode = || Text::translate("gameMode.creative", vec![]);
    assert_eq!(
        told(&packets, server.session_of(op).unwrap()),
        [
            Text::translate("commands.gamemode.success.self", vec![mode()]),
            Text::translate(
                "commands.gamemode.success.other",
                vec![player_display_name("Guest", GUEST), mode()]
            ),
            Text::translate(
                "commands.gamemode.success.other",
                vec![player_display_name("Nether", THIRD), mode()]
            ),
        ]
    );
    assert_eq!(
        told(&packets, server.session_of(nether_player).unwrap()),
        [Text::translate("gameMode.changed", vec![mode()])]
    );
    assert_eq!(mode_in(server, nether, nether_player), GameMode::Creative);
}

fn a_mode_set_before_a_dimension_change_reaches_the_own_entry(server: &mut PlayServer, op: Entity) {
    let guest = anchor_of(server, GUEST);
    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("gamemode spectator"),
        },
    );
    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("execute in minecraft:the_nether run tp @s 0 100 0"),
        },
    );

    let (op, guest) = (
        server.session_of(op).unwrap(),
        server.session_of(guest).unwrap(),
    );
    let packets = server.ticks_all(3);

    let mut modes: Vec<GameMode> = Vec::new();
    for (id, body) in host_app::player_info(&host_app::sent_to(op, packets.clone())) {
        if id != ClientboundPlayerInfoUpdate::ID {
            continue;
        }
        let update = ClientboundPlayerInfoUpdate::decode(&mut body.as_slice()).unwrap();
        if update.actions.update_game_mode() {
            modes.extend(
                update
                    .entries
                    .iter()
                    .filter(|entry| entry.player_uuid == OPERATOR)
                    .map(|entry| entry.game_mode),
            );
        }
    }
    assert_eq!(modes, [GameMode::Spectator]);
    assert!(
        !host_app::player_info(&host_app::sent_to(guest, packets))
            .iter()
            .any(|(id, _)| *id == ClientboundPlayerInfoRemove::ID),
        "PLIST-SCP-001: a player in another dimension stays in the player list"
    );
}

#[test]
fn an_admin_message_reaches_only_the_other_listed_operators_of_every_dimension() {
    const WATCHER: Uuid = Uuid::from_u128(3);
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins(VanillaCommandsPlugin);
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        &[(OPERATOR, 2), (WATCHER, 2)],
        2,
    );
    let (op, _) = server.join(OPERATOR, "Op");
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let (watcher, _) = server.join_in(nether, WATCHER, "Watcher");
    let (guest, _) = server.join(GUEST, "Guest");
    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("gamemode spectator"),
        },
    );
    let packets = server.ticks_all(2);
    let admin = Text::translate(
        "chat.type.admin",
        vec![
            player_display_name("Op", OPERATOR),
            Text::translate(
                "commands.gamemode.success.self",
                vec![Text::translate("gameMode.spectator", vec![])],
            ),
        ],
    )
    .styled(
        Style::new()
            .color(mcrs_minecraft_text::Color::GRAY)
            .italic(),
    );
    let admin_to = |session: PlayerSession| -> Vec<Text<Named>> {
        packets
            .iter()
            .filter(|packet| {
                matches!(&packet.target, PacketTarget::PlayerSet(set) if set.contains(&session))
            })
            .filter_map(|packet| match &packet.data {
                PacketPayload::SystemChat { content, .. } => Some(content.clone().map(&ItemHoverMap).unwrap()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(admin_to(server.session_of(watcher).unwrap()), [admin]);
    assert!(admin_to(server.session_of(guest).unwrap()).is_empty());
    assert!(admin_to(server.session_of(op).unwrap()).is_empty());
}

#[test]
fn a_player_of_another_dimension_is_found_by_name_until_it_leaves() {
    let mut server = start_in(
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        Limits::default(),
    );
    let (op, _) = server.join(OPERATOR, "Op");
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let (guest, _) = server.join_in(nether, GUEST, "Guest");
    let found = translated("commands.execute.conditional.pass_count", &["1"]);
    let asks = |server: &mut PlayServer| {
        let mut packets = command(server, op, "execute if entity Guest");
        packets.extend(server.ticks(op, 1));
        chats(&packets)
    };
    assert_eq!(asks(&mut server), std::slice::from_ref(&found));

    command(
        &mut server,
        op,
        "execute in minecraft:the_end run tp Guest 0 100 0",
    );
    server.ticks_all(3);
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    assert!(server.seen_in(end, guest).is_some());
    assert_eq!(asks(&mut server), [found]);

    let (connection, _frames) = server.connect(guest);
    server
        .app
        .world_mut()
        .entity_mut(connection)
        .remove::<ServerSideConnection>();
    server.ticks_all(5);
    let online: Vec<&str> = server
        .app
        .world()
        .resource::<OnlinePlayers>()
        .iter()
        .map(|(_, player)| player.name.as_str())
        .collect();
    assert_eq!(online, ["Op"]);
    assert_eq!(
        asks(&mut server),
        [red(translated("commands.execute.conditional.fail", &[]))]
    );
}

pub(crate) fn translated(key: &'static str, with: &[&str]) -> Text<Named> {
    Text::translate(
        key,
        with.iter()
            .map(|&text| Text::plain(text.to_owned()))
            .collect::<Vec<Text<Named>>>(),
    )
}

pub(crate) fn moved_to(player: Text<Named>, at: [&str; 3]) -> Text<Named> {
    let mut with = vec![player];
    with.extend(at.map(|axis| Text::plain(axis.to_owned())));
    Text::translate("commands.teleport.success.location.single", with)
}

pub(crate) fn red(text: Text<Named>) -> Text<Named> {
    Text::plain("")
        .child(text)
        .styled(Style::new().color(mcrs_minecraft_text::Color::RED))
}

#[test]
fn fill_tells_the_player_that_a_world_without_block_simulation_does_not_change() {
    let mut app = command_host_on(host_app::make_bare_host_app(), Limits::default());
    app.add_plugins(LiveColumnsPlugin);
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    let (op, _) = server.join(OPERATOR, "Op");
    queue_stone_column(&server, 0, 0);
    assert_eq!(
        crate::support::replies(&mut server, op, "fill 1 64 1 1 64 1 minecraft:stone"),
        [red(Text::plain(
            "The blocks of this world cannot change: the server has no block simulation"
        ))]
    );
}

#[test]
fn execute_conditions_test_players_predicates_blocks_and_block_entities() {
    let mut app = command_host(Limits::default());
    app.insert_resource(raining());
    app.insert_resource(test_item_table());
    app.add_plugins(VanillaBlocksPlugin);
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    let (op, _) = server.join(OPERATOR, "Op");
    server.join(GUEST, "Guest");
    conditions_report_their_result(&mut server, op);
    predicates_are_tested_by_definition(&mut server, op);
    predicates_see_the_rain(&mut server, op);
    queue_stone_column(&server, 0, 0);
    block_entity_data_is_tested(&mut server, op);
    blocks_and_heights_are_read(&mut server, op);
}

fn conditions_report_their_result(server: &mut PlayServer, op: Entity) {
    let pass = translated("commands.execute.conditional.pass", &[]);
    let fail = red(translated("commands.execute.conditional.fail", &[]));
    let one = translated("commands.execute.conditional.pass_count", &["1"]);
    let cases = [
        (
            "execute if entity @a",
            vec![translated(
                "commands.execute.conditional.pass_count",
                &["2"],
            )],
        ),
        (
            "execute unless entity @a",
            vec![red(translated(
                "commands.execute.conditional.fail_count",
                &["2"],
            ))],
        ),
        ("execute unless entity @a[name=Nobody]", vec![pass.clone()]),
        ("execute if entity @a[name=Nobody]", vec![fail]),
        ("execute as @a if entity @s", vec![one.clone(), one]),
        ("execute if dimension minecraft:overworld", vec![pass]),
        (
            "execute if dimension minecraft:the_nether",
            vec![red(translated(
                "argument.dimension.invalid",
                &["minecraft:the_nether"],
            ))],
        ),
    ];
    for (line, expected) in cases {
        assert_eq!(chats(&command(server, op, line)), expected, "{line}");
    }
}

fn predicates_are_tested_by_definition(server: &mut PlayServer, op: Entity) {
    let pass = translated("commands.execute.conditional.pass", &[]);
    let fail = red(translated("commands.execute.conditional.fail", &[]));
    let cases = [
        (
            r#"execute if predicate {type:"minecraft:random_chance",chance:1.0f}"#,
            pass.clone(),
        ),
        (
            r#"execute if predicate {type:"minecraft:random_chance",chance:0.0f}"#,
            fail.clone(),
        ),
        (
            r#"execute unless predicate {type:"minecraft:random_chance",chance:0.0f}"#,
            pass.clone(),
        ),
        (
            r#"execute if predicate {type:"minecraft:entity_properties",entity:"this",predicate:{entity_type:"minecraft:player"}}"#,
            pass,
        ),
    ];
    for (line, expected) in cases {
        assert_eq!(chats(&command(server, op, line)), [expected], "{line}");
    }
    let unknown = command(server, op, "execute if predicate minecraft:nope");
    assert_eq!(
        chats(&unknown).first(),
        Some(&red(said(
            "argument.resource_or_id.no_such_element",
            vec![name("minecraft:nope"), name("minecraft:predicate")],
        )))
    );
}

fn predicates_see_the_rain(server: &mut PlayServer, op: Entity) {
    let pass = translated("commands.execute.conditional.pass", &[]);
    let fail = red(translated("commands.execute.conditional.fail", &[]));
    let cases = [
        (
            r#"execute if predicate {type:"minecraft:weather_check",raining:true}"#,
            pass,
        ),
        (
            r#"execute if predicate {type:"minecraft:weather_check",raining:false}"#,
            fail,
        ),
    ];
    for (line, expected) in cases {
        assert_eq!(chats(&command(server, op, line)), [expected], "{line}");
    }
}

fn block_entity_data_is_tested(server: &mut PlayServer, op: Entity) {
    let chest = TypedBlockEntity::chest(
        mcrs_voxel::BlockPos::new(8, 63, 8),
        "minecraft:chests/simple_dungeon".to_owned(),
        5,
    );
    let empty = TypedBlockEntity::Chest(mcrs_minecraft_block_entity::ContainerData {
        x: 9,
        y: 63,
        z: 8,
        loot_table: None,
        loot_table_seed: 0,
        items: Vec::new(),
        custom_name: None,
        lock: None,
        components: None,
    });
    server.at_tick_start(move |world| {
        place_block_entity(world, chest);
        place_block_entity(world, empty);
    });
    let pass = translated("commands.execute.conditional.pass", &[]);
    let fail = red(translated("commands.execute.conditional.fail", &[]));
    let cases = [
        ("execute if block ~1 ~-1 ~ stone{Items:[]}", pass.clone()),
        ("execute if block ~ ~-1 ~ stone{Items:[]}", fail.clone()),
        ("execute if block ~ ~-1 ~ stone{}", pass.clone()),
        (
            "execute if block ~ ~-1 ~ stone{x:8,y:63,z:8,id:\"minecraft:chest\",components:{}}",
            pass.clone(),
        ),
        (
            "execute if block ~ ~-1 ~ stone{LootTable:\"minecraft:chests/simple_dungeon\",LootTableSeed:5L}",
            pass,
        ),
        ("execute if block ~ ~-2 ~ stone{}", fail),
    ];
    for (line, expected) in cases {
        assert_eq!(chats(&command(server, op, line)), [expected], "{line}");
    }
}

fn blocks_and_heights_are_read(server: &mut PlayServer, op: Entity) {
    let pass = translated("commands.execute.conditional.pass", &[]);
    let fail = red(translated("commands.execute.conditional.fail", &[]));
    let unloaded = red(translated("argument.pos.unloaded", &[]));
    let cases = [
        ("execute if loaded ~ ~ ~", pass.clone()),
        ("execute if loaded 100000 64 100000", fail.clone()),
        ("execute if loaded ~ 99999 ~", pass.clone()),
        ("execute if block ~ ~-1 ~ minecraft:stone", pass.clone()),
        ("execute if block ~ ~ ~ air", pass.clone()),
        ("execute unless block ~ ~-1 ~ stone", fail.clone()),
        ("execute if block ~ ~ ~ stone", fail.clone()),
        (
            "execute if block ~ ~-1 ~ #minecraft:base_stone_overworld",
            pass.clone(),
        ),
        (
            "execute if block ~ ~ ~ #minecraft:base_stone_overworld",
            fail.clone(),
        ),
        (
            "execute unless block ~ ~-1 ~ #minecraft:base_stone_overworld",
            fail,
        ),
        (
            "execute unless block ~ ~ ~ #minecraft:base_stone_overworld",
            pass.clone(),
        ),
        (
            "execute if block ~ 1000 ~ air",
            red(translated("argument.pos.outofworld", &[])),
        ),
        ("execute if block 100000 64 100000 stone", unloaded.clone()),
        (
            "execute positioned 100000 64 100000 positioned over world_surface run tp @s ~ ~ ~",
            unloaded,
        ),
    ];
    for (line, expected) in cases {
        assert_eq!(chats(&command(server, op, line)), [expected], "{line}");
    }
    assert!(
        chats(&command(
            server,
            op,
            "execute as @s if block 100000 64 100000 stone run tp @s 0 64 0"
        ))
        .is_empty()
    );
    command(
        server,
        op,
        "execute positioned 3.5 100 4.5 positioned over world_surface run tp @s ~ ~ ~",
    );
    assert_eq!(
        transform(server, op).translation,
        DVec3::new(3.5, 64.0, 4.5)
    );
}

fn raining() -> Weather {
    let weather = Weather {
        raining: true,
        ..Weather::default()
    };
    Weather {
        level: weather.initial_level(),
        ..weather
    }
}

fn weather_events_after_clear_in_rain(dimensions: &[(&str, &str)]) -> Vec<Vec<Vec<GameEventKind>>> {
    let mut app = command_host(Limits::default());
    app.insert_resource(raining());
    app.add_plugins((ServerStateHostPlugin, ServerStatePlugin));
    let mut server = PlayServer::start_in(app, dimensions, &[(OPERATOR, 2)], 0);
    let labels: Vec<Entity> = dimensions
        .iter()
        .map(|(key, _)| host_app::label_of(&server.app, key))
        .collect();
    let (op, _) = server.join(OPERATOR, "Op");
    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("weather clear"),
        },
    );
    let mut ticks = vec![Vec::new(); labels.len()];
    for _ in 0..120 {
        let packets = host_app::tick(&mut server.app);
        for (&label, ticks) in labels.iter().zip(&mut ticks) {
            let events: Vec<GameEventKind> = packets
                .iter()
                .filter(
                    |packet| matches!(packet.target, PacketTarget::AllInDim(dim) if dim == label),
                )
                .filter_map(|packet| match packet.data {
                    PacketPayload::GameEvent(ClientboundGameEvent { game_event }) => {
                        Some(game_event)
                    }
                    _ => None,
                })
                .collect();
            if !events.is_empty() {
                ticks.push(events);
            }
        }
    }
    ticks
}

#[test]
fn weather_clear_in_rain_stops_once_in_each_weather_dimension_with_or_without_players() {
    let dimensions = weather_events_after_clear_in_rain(&[
        ("minecraft:overworld", "minecraft:overworld"),
        ("test:sky", "minecraft:overworld"),
        ("minecraft:the_nether", "minecraft:the_nether"),
    ]);
    let ticks = &dimensions[0];

    let stop = 0.190_000_68;
    assert_eq!(ticks.len(), 101);
    assert_eq!(
        ticks[80],
        [
            GameEventKind::RainLevelChange(stop),
            GameEventKind::EndRaining,
            GameEventKind::RainLevelChange(stop),
            GameEventKind::ThunderLevelChange(0.0),
        ]
    );
    assert_eq!(ticks[100], [GameEventKind::RainLevelChange(0.0)]);
    for (index, events) in ticks.iter().enumerate().filter(|&(index, _)| index != 80) {
        assert!(
            matches!(events[..], [GameEventKind::RainLevelChange(_)]),
            "tick {index}: {events:?}"
        );
    }
    assert_eq!(
        dimensions,
        [ticks.clone(), ticks.clone(), Vec::new()],
        "overworld, a weather dimension with no player, the nether"
    );
}

#[test]
fn with_no_weather_dimension_the_weather_command_writes_a_state_that_does_not_advance() {
    let mut app = command_host(Limits::default());
    app.insert_resource(raining());
    app.add_plugins((ServerStateHostPlugin, ServerStatePlugin));
    let mut server = PlayServer::start_in(
        app,
        &[("minecraft:the_nether", "minecraft:the_nether")],
        &[(OPERATOR, 2)],
        0,
    );
    let (op, _) = server.join(OPERATOR, "Op");
    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("weather clear 600"),
        },
    );
    let mut events = Vec::new();
    for _ in 0..30 {
        events.extend(
            host_app::tick(&mut server.app)
                .into_iter()
                .filter_map(|packet| match packet.data {
                    PacketPayload::GameEvent(ClientboundGameEvent { game_event }) => {
                        Some(game_event)
                    }
                    _ => None,
                }),
        );
    }

    assert_eq!(events, []);
    assert_eq!(
        server.app.world().resource::<Weather>(),
        &Weather {
            clear_ticks: 600,
            level: raining().level,
            ..Weather::default()
        }
    );
}

fn bridged_tick(server: &mut PlayServer) {
    server.app.update();
    between_ticks(&mut server.app);
    deliver_answers(server.app.world_mut(), Answers::All);
    server
        .app
        .world_mut()
        .run_system_cached(bridge_outbound)
        .unwrap();
}

fn bridge_packets(app: &mut bevy_app::App) {
    app.init_resource::<BridgeTelemetry>();
    app.init_resource::<PendingConnections>();
    app.init_resource::<BridgeFrames>();
    app.init_resource::<mcrs_minecraft_engine_connection::TickWake>();
    app.init_resource::<SessionAnchors>();
    app.add_systems(OutboundFlush, bridge_outbound);
}

fn connect(server: &mut PlayServer, anchor: Entity) -> Entity {
    let connection = server
        .app
        .world()
        .get::<SessionConnection>(anchor)
        .unwrap()
        .entity();
    server
        .app
        .world_mut()
        .entity_mut(connection)
        .insert((OutboundQueue::default(), ConnectionState::Game));
    connection
}

fn received_by(server: &mut PlayServer, connection: Entity) -> Vec<PacketPayload> {
    drain_queue(server.app.world_mut(), connection)
        .into_iter()
        .filter_map(|packet| match packet {
            QueuedPacket::Payload(payload) => Some(payload),
            _ => None,
        })
        .collect()
}

#[test]
fn a_join_in_the_tick_of_a_weather_step_gets_each_step_once() {
    let mut app = command_host(Limits::default());
    app.insert_resource(Weather {
        raining: true,
        ..Weather::default()
    });
    app.add_plugins((ServerStateHostPlugin, ServerStatePlugin));
    bridge_packets(&mut app);
    let mut server = PlayServer::start_in(
        app,
        &[("minecraft:overworld", "minecraft:overworld")],
        &[(OPERATOR, 2)],
        0,
    );
    server.app.world_mut().resource_mut::<Weather>().level.rain = 0.5;
    bridged_tick(&mut server);

    let dim = server.dim;
    let anchor = server.admit(dim, OPERATOR, "Op");
    let connection = connect(&mut server, anchor);
    let rains: Vec<f32> = (0..10)
        .map(|_| {
            bridged_tick(&mut server);
            server.app.world().resource::<Weather>().level.rain
        })
        .collect();

    let received = received_by(&mut server, connection);
    let login = received
        .iter()
        .position(|payload| matches!(payload, PacketPayload::PlayerLogin(_)))
        .expect("a login is sent");
    let rain_events = |payloads: &[PacketPayload]| -> Vec<f32> {
        payloads
            .iter()
            .filter_map(|payload| match payload {
                PacketPayload::GameEvent(ClientboundGameEvent {
                    game_event: GameEventKind::RainLevelChange(rain),
                }) => Some(*rain),
                _ => None,
            })
            .collect()
    };
    assert_eq!(rain_events(&received[..login]), Vec::<f32>::new());
    let after_login = rain_events(&received[login..]);
    let first = rains
        .iter()
        .position(|&rain| Some(&rain) == after_login.first())
        .expect("the level packets carry a rain strength of a tick");
    assert_eq!(after_login, rains[first..]);
}

#[test]
fn a_join_in_the_tick_of_a_clock_edit_elsewhere_gets_the_edit_after_its_level_packets() {
    let mut app = command_host(Limits::default());
    bridge_packets(&mut app);
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:the_nether", "minecraft:the_nether"),
            ("minecraft:overworld", "minecraft:overworld"),
        ],
        &[(OPERATOR, 2)],
        0,
    );
    let nether = server.dim;
    let operator = server.admit(nether, OPERATOR, "Op");
    for _ in 0..3 {
        bridged_tick(&mut server);
    }

    server.queue(
        operator,
        &ServerboundChatCommand {
            command: Bounded("time of minecraft:overworld set 1000"),
        },
    );
    let overworld = host_app::label_of(&server.app, "minecraft:overworld");
    let guest = server.admit(overworld, GUEST, "Guest");
    let connection = connect(&mut server, guest);
    for _ in 0..3 {
        bridged_tick(&mut server);
    }

    let latest: Vec<i64> = received_by(&mut server, connection)
        .iter()
        .filter_map(|payload| match payload {
            PacketPayload::SetTime(time) => {
                time.clocks.iter().map(|clock| clock.total_ticks.0).max()
            }
            _ => None,
        })
        .collect();
    assert_eq!(latest, [0, 1000]);
}

#[test]
fn execute_changes_the_source_and_an_observer_can_cancel_the_command() {
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");
    let (guest, _) = server.join(GUEST, "Guest");
    errors_are_reported_only_outside_a_fork(&mut server, op);
    modifiers_change_the_source(&mut server, op, guest);
    a_cancelled_command_sends_nothing(&mut server, op);
}

fn modifiers_change_the_source(server: &mut PlayServer, op: Entity, guest: Entity) {
    let cases = [
        (
            "execute positioned 1 64 1 run tp @s ~ ~ ~",
            (1.5, 64.0, 1.5),
            None,
        ),
        (
            "execute positioned 1.7 64 -0.2 align xz run tp @s ~ ~ ~",
            (1.0, 64.0, -1.0),
            None,
        ),
        (
            "execute positioned 0.5 64 0.5 facing 10.5 64 0.5 run tp @s ~ ~ ~ ~ ~",
            (0.5, 64.0, 0.5),
            Some((-90.0, 0.0)),
        ),
        (
            "execute positioned 0.5 64 0.5 facing 0.5 64 10.5 run tp @s ~ ~ ~ ~ ~",
            (0.5, 64.0, 0.5),
            Some((0.0, 0.0)),
        ),
        (
            "execute rotated 30 0 rotated ~15 0 run tp @s ~ ~ ~ ~ ~",
            (0.5, 64.0, 0.5),
            Some((45.0, 0.0)),
        ),
        (
            "execute positioned 5 70 5 positioned as Op run tp @s ~ ~ ~",
            (0.5, 64.0, 0.5),
            None,
        ),
    ];
    for (line, (x, y, z), rotation) in cases {
        command(server, op, line);
        let transform = transform(server, op);
        assert_eq!(transform.translation, DVec3::new(x, y, z), "{line}");
        if let Some((yaw, pitch)) = rotation {
            assert_eq!(
                (transform.rotation.yaw(), transform.rotation.pitch()),
                (yaw, pitch),
                "{line}"
            );
        }
    }
    let packets = command(
        server,
        op,
        "execute positioned 0.5 64 0.5 anchored eyes facing 0.5 64 10.5 run tp @s ~ ~ ~ ~ ~",
    );
    assert_eq!(
        chats(&packets),
        [moved_to(
            player_display_name("Op", OPERATOR),
            ["0.500000", "64.000000", "0.500000"]
        )]
    );
    let rotation = transform(server, op).rotation;
    let looks_down = 1.62f32.atan2(10.0).to_degrees();
    assert!(
        rotation.yaw().abs() < 1e-3 && (rotation.pitch() - looks_down).abs() < 1e-3,
        "the player looks from its eyes 1.62 above the target 10 blocks south: {rotation:?}"
    );

    command(server, op, "execute as Guest run tp @s 20 70 20");
    assert_eq!(
        transform(server, guest).translation,
        DVec3::new(20.5, 70.0, 20.5)
    );
    command(server, op, "execute at Guest run tp @s ~ ~ ~");
    assert_eq!(
        transform(server, op).translation,
        DVec3::new(20.5, 70.0, 20.5)
    );
    command(server, op, "execute as @a run tp @s 3 80 3");
    assert_eq!(
        transform(server, guest).translation,
        DVec3::new(3.5, 80.0, 3.5)
    );
}

fn errors_are_reported_only_outside_a_fork(server: &mut PlayServer, op: Entity) {
    let invalid = red(translated("commands.teleport.invalidPosition", &[]));
    let cases = [
        (
            "execute positioned ~ ~ ~ run tp @s 0 25000000 0",
            vec![invalid],
        ),
        ("execute as @s run tp @s 0 25000000 0", vec![]),
    ];
    for (line, expected) in cases {
        assert_eq!(chats(&command(server, op, line)), expected, "{line}");
    }
}

fn a_cancelled_command_sends_nothing(server: &mut PlayServer, op: Entity) {
    fn cancel_for_known_players(
        mut event: On<CommandEvent>,
        targets: bevy_ecs::prelude::Res<CommandTargets>,
    ) {
        let event = event.event_mut();
        event.cancelled = targets
            .players
            .iter()
            .any(|player| player.entity == Some(event.player()));
    }
    server.at_tick_start(|world| {
        world.add_observer(cancel_for_known_players);
    });

    assert_eq!(
        chats(&command(server, op, "echo 3")),
        Vec::<Text<Named>>::new()
    );
}

#[test]
fn execute_stops_at_the_fork_and_sequence_limits() {
    let mut server = with_limits(Limits {
        forks: 1,
        ..Limits::default()
    });
    let (op, _) = server.join(OPERATOR, "Op");
    assert_eq!(
        chats(&command(
            &mut server,
            op,
            "execute positioned ~ ~ ~ run tp @s 1 64 1"
        )),
        [red(translated("command.forkLimit", &["1"]))]
    );

    let mut server = with_limits(Limits {
        sequence: 2,
        ..Limits::default()
    });
    let (op, _) = server.join(OPERATOR, "Op");
    let (guest, _) = server.join(GUEST, "Guest");
    let told = chats(&command(&mut server, op, "execute as @a run tp @s 1 64 1"));
    let at = |server: &mut PlayServer, player| transform(server, player).translation;
    assert_eq!(
        (told, at(&mut server, op), at(&mut server, guest)),
        (
            vec![moved_to(
                player_display_name("Op", OPERATOR),
                ["1.500000", "64.000000", "1.500000"]
            )],
            DVec3::new(1.5, 64.0, 1.5),
            DVec3::new(8.5, 64.0, 8.5)
        ),
        "one stage and the run of the first player fit in a sequence of 2"
    );
    let (mut server, op, _) = two_dimensions(Limits {
        sequence: 3,
        ..Limits::default()
    });
    assert_eq!(
        chats(&command(
            &mut server,
            op,
            "execute as @a in minecraft:the_nether run tp Nether 0 64 0"
        )),
        [moved_to(
            player_display_name("Nether", THIRD),
            ["0.500000", "64.000000", "0.500000"]
        )],
        "two stages and one run fit in a sequence of 3"
    );
}

pub(crate) const THIRD: Uuid = Uuid::from_u128(3);

pub(crate) fn two_dimensions(limits: Limits) -> (PlayServer, Entity, Entity) {
    let mut server = start_in(
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        limits,
    );
    let (op, _) = server.join(OPERATOR, "Op");
    server.join(GUEST, "Guest");
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let (player, _) = server.join_in(nether, THIRD, "Nether");
    (server, op, player)
}

#[test]
fn execute_in_runs_forks_and_moves_the_source_across_dimensions() {
    let (mut server, op, player) = two_dimensions(Limits::default());
    execute_in_runs_in_the_named_dimension(&mut server, op, player);
    a_forked_chain_keeps_its_fork(&mut server, op);
    execute_in_moves_the_source_player(&mut server, op);
}

fn execute_in_runs_in_the_named_dimension(server: &mut PlayServer, op: Entity, player: Entity) {
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let pass = translated("commands.execute.conditional.pass", &[]);
    let cases = [
        (
            "execute in minecraft:the_nether if dimension minecraft:the_nether",
            vec![pass.clone()],
        ),
        (
            "execute in minecraft:overworld if dimension minecraft:overworld",
            vec![pass],
        ),
        (
            "execute in minecraft:the_nether if entity @a",
            vec![translated(
                "commands.execute.conditional.pass_count",
                &["3"],
            )],
        ),
        (
            "execute in minecraft:the_nether if entity @a[distance=0..]",
            vec![translated(
                "commands.execute.conditional.pass_count",
                &["1"],
            )],
        ),
        (
            "execute in minecraft:the_nether in minecraft:overworld if entity @a[distance=0..]",
            vec![translated(
                "commands.execute.conditional.pass_count",
                &["2"],
            )],
        ),
        (
            "execute in minecraft:nowhere run tp Nether 0 64 0",
            vec![red(translated(
                "argument.dimension.invalid",
                &["minecraft:nowhere"],
            ))],
        ),
        (
            "execute as @s in minecraft:nowhere run tp Nether 0 64 0",
            vec![],
        ),
        (
            "execute in minecraft:the_nether run tp Nobody 0 64 0",
            vec![red(translated("argument.entity.notfound.entity", &[]))],
        ),
    ];
    for (line, expected) in cases {
        let mut packets = command(server, op, line);
        packets.extend(server.ticks(op, 1));
        assert_eq!(chats(&packets), expected, "{line}");
    }

    let packets = command(
        server,
        op,
        "execute positioned 800.0 64 -160.0 in minecraft:the_nether run tp Nether ~ ~ ~",
    );
    assert_eq!(
        chats(&packets),
        [moved_to(
            player_display_name("Nether", THIRD),
            ["100.000000", "64.000000", "-20.000000"]
        )],
        "the operator hears from the Nether"
    );
    assert_eq!(
        transform_in(server, nether, player).translation,
        DVec3::new(100.0, 64.0, -20.0)
    );
}

fn a_forked_chain_keeps_its_fork(server: &mut PlayServer, op: Entity) {
    let line = "execute as @a in minecraft:the_nether run tp Nether 0 64 0";
    let moved = moved_to(
        player_display_name("Nether", THIRD),
        ["0.500000", "64.000000", "0.500000"],
    );
    assert_eq!(
        chats(&command(server, op, line)),
        [moved.clone(), moved.clone(), moved]
    );
    assert!(
        chats(&command(
            server,
            op,
            "execute as @a in minecraft:the_nether run tp Nobody 0 64 0"
        ))
        .is_empty()
    );
}

fn execute_in_moves_the_source_player(server: &mut PlayServer, op: Entity) {
    use mcrs_minecraft_core::RelativeFlags;
    let overworld = server.dim;
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");

    let packets = command(
        server,
        op,
        "execute in minecraft:the_nether run tp @s 0 100 0",
    );

    assert!(server.seen_in(overworld, op).is_none());
    assert_eq!(
        transform_in(server, nether, op).translation,
        DVec3::new(0.5, 100.0, 0.5)
    );
    let flags: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerPosition(position) => Some(position.flags),
            _ => None,
        })
        .collect();
    assert_eq!(flags, [RelativeFlags::ROTATION], "the position is absolute");
    assert_eq!(
        chats(&packets),
        [moved_to(
            player_display_name("Op", OPERATOR),
            ["0.500000", "100.000000", "0.500000"]
        )]
    );
    assert_eq!(
        chats(&command(
            server,
            op,
            "execute in minecraft:the_nether if entity @a[distance=..5]"
        )),
        [translated(
            "commands.execute.conditional.pass_count",
            &["1"]
        )],
        "the next command finds the player where it went"
    );
}

type MessageArg = mcrs_minecraft_text::TranslateArg<mcrs_minecraft_item::ItemValue<Named>>;

pub(crate) fn said(key: &'static str, with: Vec<MessageArg>) -> Text<Named> {
    Text::translate_args(key, with)
}

pub(crate) fn name(id: &str) -> MessageArg {
    id.to_owned().into()
}

pub(crate) fn anchor_of(server: &mut PlayServer, uuid: Uuid) -> Entity {
    let world = server.app.world_mut();
    world
        .query::<(Entity, &mcrs_minecraft_engine_shared::GameProfile)>()
        .iter(world)
        .find(|(_, profile)| profile.id == uuid)
        .map(|(anchor, _)| anchor)
        .unwrap()
}

fn mode_in(server: &mut PlayServer, dim: Entity, anchor: Entity) -> GameMode {
    server.seen_in(dim, anchor).unwrap().game_mode.unwrap()
}

fn told(
    packets: &[mcrs_minecraft_engine_bus::OutboundPlayerPacket],
    session: PlayerSession,
) -> Vec<Text<Named>> {
    packets
        .iter()
        .filter(|packet| matches!(packet.target, PacketTarget::SinglePlayer(target) if target == session))
        .filter_map(|packet| match &packet.data {
            PacketPayload::SystemChat { content, .. } => Some(content.clone().map(&ItemHoverMap).unwrap()),
            _ => None,
        })
        .collect()
}

#[test]
fn nearest_compares_coordinates_across_dimensions_and_later_commands_see_the_moves() {
    let (mut server, op, nether_player) = two_dimensions(Limits::default());
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let overworld = server.dim;
    let guest = anchor_of(&mut server, GUEST);
    command(&mut server, op, "tp Guest 13.5 64 8.5");
    command(
        &mut server,
        op,
        "execute in minecraft:the_nether run tp Nether 9.5 64 8.5",
    );
    assert_eq!(
        transform_in(&mut server, nether, nether_player).translation,
        DVec3::new(9.5, 64.0, 8.5)
    );

    command(&mut server, op, "tp @p[name=!Op] ~ ~ ~");
    server.ticks_all(1);
    assert!(server.seen_in(nether, nether_player).is_none());
    assert_eq!(
        transform_in(&mut server, overworld, nether_player).translation,
        DVec3::new(8.5, 64.0, 8.5),
        "the player in the Nether at distance 1 is nearer than the guest at distance 5"
    );
    assert_eq!(
        transform_in(&mut server, overworld, guest).translation,
        DVec3::new(13.5, 64.0, 8.5)
    );

    command(
        &mut server,
        op,
        "execute in minecraft:the_nether run tp Guest 0 64 0",
    );
    let moved = chats(&command(&mut server, op, "tp @a 0 64 0"));
    assert_eq!(
        moved,
        [translated(
            "commands.teleport.success.location.multiple",
            &["3", "0.500000", "64.000000", "0.500000"]
        )]
    );
    assert!(server.seen_in(nether, guest).is_none());
    assert_eq!(
        chats(&command(
            &mut server,
            op,
            "execute if entity @a[distance=..2]"
        )),
        [translated(
            "commands.execute.conditional.pass_count",
            &["3"]
        )]
    );
}

#[derive(Clone, Copy)]
struct Mark(PlayerSession);

#[derive(Resource, Default)]
struct Marks(Vec<(usize, DVec3)>);

fn mark(worlds: &mut Worlds, Mark(player): Mark) {
    let Some(entry) = worlds.targets().players.get(player) else {
        return;
    };
    let (dimension, held) = (entry.dimension, entry.transform);
    worlds
        .world_mut()
        .get_resource_or_init::<Marks>()
        .0
        .push((dimension, held.translation));
}

#[derive(Clone, Copy)]
struct Hop(PlayerSession, usize, f64);

fn hop(worlds: &mut Worlds, Hop(player, dimension, x): Hop) {
    let rotation = worlds
        .targets()
        .players
        .get(player)
        .unwrap()
        .transform
        .rotation;
    let transform = Transform {
        translation: DVec3::new(x, 64.0, 0.5),
        rotation,
    };
    worlds
        .teleport(player, dimension, Arrival::absolute(transform))
        .unwrap();
}

fn bounce(
    call: Call,
    mut output: CommandOutput,
    mut hops: ResMut<EffectQueue<Hop>>,
    mut marks: ResMut<EffectQueue<Mark>>,
) -> CommandResult {
    let player = call.invocation.source.player.unwrap();
    for (dimension, x) in [(1, 3.5), (0, 7.5)] {
        output.effect(&mut hops, Hop(player, dimension, x));
        output.effect(&mut marks, Mark(player));
    }
    Ok(1)
}

#[test]
fn the_effects_of_one_run_apply_in_the_order_of_writing_across_effect_types() {
    let mut app = host_app::make_host_app();
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins(VanillaCommandsPlugin);
    app.add_command_effect(mark);
    app.add_command_effect(hop);
    VanillaNodesExt::add_command(&mut app, "bounce", |command| {
        command.runs(bounce);
    });
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        &[(OPERATOR, 2)],
        0,
    );
    let (op, _) = server.join(OPERATOR, "Op");
    let (_, marks) = command_to(&mut server, op, "bounce", |world| {
        world.resource::<Marks>().0.clone()
    });
    assert_eq!(
        marks,
        [
            (1, DVec3::new(3.5, 64.0, 0.5)),
            (0, DVec3::new(7.5, 64.0, 0.5))
        ]
    );
    let overworld = server.dim;
    assert_eq!(
        transform_in(&mut server, overworld, op).translation,
        DVec3::new(7.5, 64.0, 0.5)
    );
}

#[derive(Resource, Default)]
struct Teleports(u32);

#[test]
fn an_observer_cancels_or_redirects_the_teleport_of_a_player() {
    use mcrs_minecraft_core::RelativeFlags;

    const REDIRECT: DVec3 = DVec3::new(3.5, 70.0, 3.5);
    fn cancel(mut change: On<EntityTeleportChange>) {
        change.cancelled = true;
    }
    fn redirect(mut change: On<EntityTeleportChange>) {
        change.to.transform.translation = REDIRECT;
    }
    fn close(mut change: On<EntityTeleportChange>) {
        change.to.dimension = "minecraft:nowhere".parse().unwrap();
    }
    type Observe = fn(&mut World);
    let cases: [(Observe, Option<DVec3>); 3] = [
        (
            |world| {
                world.add_observer(cancel);
            },
            None,
        ),
        (
            |world| {
                world.add_observer(redirect);
            },
            Some(REDIRECT),
        ),
        (
            |world| {
                world.add_observer(close);
            },
            None,
        ),
    ];
    for (observe, redirected) in cases {
        let mut server = start();
        let (op, _) = server.join(OPERATOR, "Op");
        let dim = server.dim;
        let player = server.seen(op).entity;
        let before = transform_in(&mut server, dim, op).translation;
        server.at_tick_start(move |world| {
            observe(world);
            world.init_resource::<Teleports>();
            world.add_observer(
                |_: On<EntityTeleported>, mut teleports: ResMut<Teleports>| teleports.0 += 1,
            );
        });

        let (packets, teleports) = command_to(&mut server, op, "tp @s ~1 ~10 ~", |world| {
            world.resource::<Teleports>().0
        });

        assert_eq!(server.seen(op).entity, player);
        assert_eq!(
            transform_in(&mut server, dim, op).translation,
            redirected.unwrap_or(before)
        );
        assert_eq!(teleports, u32::from(redirected.is_some()));
        let sent: Vec<(DVec3, RelativeFlags)> = packets
            .iter()
            .filter_map(|packet| match packet {
                PacketPayload::PlayerPosition(position) => {
                    Some((position.position, position.flags))
                }
                _ => None,
            })
            .collect();
        let absolute = redirected.map(|at| (at, RelativeFlags::default()));
        assert_eq!(sent, absolute.into_iter().collect::<Vec<_>>());
        let answer = match redirected {
            Some(_) => moved_to(
                player_display_name("Op", OPERATOR),
                ["3.500000", "70.000000", "3.500000"],
            ),
            None => red(translated("command.failed", &[])),
        };
        assert_eq!(chats(&packets), [answer]);
    }
}

fn client_tree_of(
    packets: &[PacketPayload],
) -> mcrs_minecraft_command_argument_vanilla::ClientGraph {
    let decoded = sent_tree(packets);
    let graph =
        mcrs_minecraft_command_argument_vanilla::client_tree(&decoded.nodes, decoded.root, &[])
            .unwrap();
    assert_eq!(graph.node_count(), decoded.nodes.len());
    graph
}

#[test]
fn data_get_entity_reads_a_player_through_the_player_file_codec() {
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");

    let [whole] = chats(&command(&mut server, op, "data get entity @p"))
        .try_into()
        .unwrap();
    let TextContent::Translate {
        translate, with, ..
    } = &whole.content
    else {
        panic!("{whole:?}");
    };
    assert_eq!(translate, "commands.data.entity.query");
    let [TranslateArg::Text(_), TranslateArg::Text(data)] = with.as_slice() else {
        panic!("{with:?}");
    };
    let data = plain(std::slice::from_ref(data)).concat();
    for entry in [
        "Pos: [8.5d, 64.0d, 8.5d]",
        "playerGameType: 1",
        "foodLevel: 20",
        "Dimension: \"minecraft:overworld\"",
    ] {
        assert!(data.contains(entry), "{entry} in {data}");
    }
    assert!(!data.contains("DataVersion"), "{data}");

    let cases = [
        (
            "data get entity @p Pos",
            said(
                "commands.data.entity.query",
                vec![
                    MessageArg::Text(player_display_name("Op", OPERATOR)),
                    name("[8.5d, 64.0d, 8.5d]"),
                ],
            ),
        ),
        (
            "data get entity @p foodSaturationLevel -0.004",
            said(
                "commands.data.entity.get",
                vec![
                    name("foodSaturationLevel"),
                    MessageArg::Text(player_display_name("Op", OPERATOR)),
                    name("-0.00"),
                    (-1).into(),
                ],
            ),
        ),
        (
            "data get entity @p Pos 2",
            red(said("commands.data.get.invalid", vec![name("Pos")])),
        ),
        (
            "data get entity @p NoSuchKey",
            red(said(
                "arguments.nbtpath.nothing_found",
                vec![name("NoSuchKey")],
            )),
        ),
    ];
    for (line, message) in cases {
        assert_eq!(chats(&command(&mut server, op, line)), [message], "{line}");
    }
}

#[test]
fn data_get_block_reads_the_saved_data_of_a_block_entity() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (op, _) = server.join(OPERATOR, "Op");
    server.at_tick_start(|world| {
        place_block_entity(
            world,
            TypedBlockEntity::chest(
                mcrs_voxel::BlockPos::new(8, 63, 8),
                "minecraft:chests/simple_dungeon".to_owned(),
                5,
            ),
        );
    });

    let [whole] = chats(&command(&mut server, op, "data get block 8 63 8"))
        .try_into()
        .unwrap();
    let TextContent::Translate {
        translate, with, ..
    } = &whole.content
    else {
        panic!("{whole:?}");
    };
    assert_eq!(translate, "commands.data.block.query");
    let [_, _, _, TranslateArg::Text(data)] = with.as_slice() else {
        panic!("{with:?}");
    };
    let data = plain(std::slice::from_ref(data)).concat();
    for entry in [
        "id: \"minecraft:chest\"",
        "x: 8",
        "y: 63",
        "components: {}",
        "LootTableSeed: 5L",
    ] {
        assert!(data.contains(entry), "{entry} in {data}");
    }

    let invalid = red(said("commands.data.block.invalid", vec![]));
    let cases = [
        (
            "data get block 8 63 8 id",
            said(
                "commands.data.block.query",
                vec![8.into(), 63.into(), 8.into(), name("\"minecraft:chest\"")],
            ),
        ),
        (
            "data get block 8 63 8 x 2",
            said(
                "commands.data.block.get",
                vec![
                    name("x"),
                    8.into(),
                    63.into(),
                    8.into(),
                    name("2.00"),
                    16.into(),
                ],
            ),
        ),
        ("data get block 8 62 8", invalid.clone()),
        ("data get block 8 62 8 x", invalid),
        (
            "data get block 8 1000 8",
            red(said("argument.pos.outofworld", vec![])),
        ),
        (
            "data get block 100000 63 100000",
            red(said("argument.pos.unloaded", vec![])),
        ),
    ];
    for (line, message) in cases {
        assert_eq!(chats(&command(&mut server, op, line)), [message], "{line}");
    }
}

fn operator_tree(add_command_plugins: fn(&mut bevy_app::App)) -> Vec<u8> {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    add_command_plugins(&mut app);
    let mut server = PlayServer::start(app, &[(OPERATOR, 4)], 0);
    let (_, packets) = server.join(OPERATOR, "Op");
    packets
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::Commands { packet, .. } => Some(packet.to_vec()),
            _ => None,
        })
        .expect("the player receives its tree on joining")
}

#[test]
fn the_commands_packet_does_not_depend_on_the_order_of_the_command_plugins() {
    let vanilla_first = operator_tree(|app| {
        app.add_plugins((
            VanillaCommandsPlugin,
            ServerStateCommandsPlugin,
            AccessCommandsPlugin,
            ChatCommandsPlugin,
            LocateCommandPlugin,
        ));
    });
    let locate_first = operator_tree(|app| {
        app.add_plugins((
            LocateCommandPlugin,
            ChatCommandsPlugin,
            AccessCommandsPlugin,
            ServerStateCommandsPlugin,
            VanillaCommandsPlugin,
        ));
    });
    assert_eq!(vanilla_first, locate_first);
    let packets = [PacketPayload::Commands {
        packet: vanilla_first.into(),
        life: PacketLife::Held,
    }];
    assert_eq!(
        root_literals(&packets),
        [
            "attribute",
            "execute",
            "damage",
            "data",
            "difficulty",
            "effect",
            "me",
            "fill",
            "forceload",
            "gamemode",
            "gamerule",
            "kick",
            "kill",
            "list",
            "locate",
            "msg",
            "tell",
            "w",
            "say",
            "summon",
            "teleport",
            "tp",
            "tick",
            "time",
            "weather",
            "banlist",
            "ban",
            "deop",
            "op",
            "pardon",
            "stop",
            "whitelist",
            "environmentattribute"
        ]
    );
}

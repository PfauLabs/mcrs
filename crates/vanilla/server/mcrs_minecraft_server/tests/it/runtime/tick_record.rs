use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Query, Res};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_dimension_job_fixtures::JobAnswer;
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget};
use mcrs_minecraft_engine_cells::DimensionExecutor;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension, DimensionLabel};
use mcrs_minecraft_engine_health::{Died, RespawnRequest, Revived};
use mcrs_minecraft_engine_inventory_menu::{MenuButtons, MenuCommandsExt, MenuParts};
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_section::SectionIndex;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind};
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundAttack, ServerboundChatCommand, ServerboundClientCommand,
    ServerboundPlayerAction, ServerboundPlayerLoaded,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_wire::{Bounded, VarInt};
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

use crate::host_app::{self, Arrival, PlayServer, label_of, player_of, sent_to};
use crate::mob::mob_replication::mobs_in;
use crate::support::{StackValue, dropped, read_stack_value, write_block};
use crate::world::world_server::{
    BlockRules, OVERWORLD, WorldServer, block_state, wait_for_generation,
};

const PLATFORM_Y: i32 = 116;
const TICKS: usize = 260;
const KILL_BOB: usize = 115;
const KILL_CAT: usize = 200;
const KILL_ANN: usize = 215;
const TORCH: BlockPos = BlockPos::new(10, 117, 9);
const SAND_START: BlockPos = BlockPos::new(3, 122, 3);
const SAND_REST: BlockPos = BlockPos::new(3, PLATFORM_Y + 1, 3);
const NAMES: [&str; 3] = ["ann", "bob", "cat"];

#[derive(Clone)]
struct InstantRespawnPlugin;

impl Plugin for InstantRespawnPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(give_kit)
            .add_systems(FixedUpdate, respawn_cat_at_death.in_set(DamageSet::Report));
    }
}

fn respawn_cat_at_death(
    mut deaths: MessageReader<Died>,
    players: Query<(&GameProfile, &Transform)>,
    dimension: Res<DimensionLabel>,
    mut requests: MessageWriter<RespawnRequest>,
) {
    for death in deaths.read() {
        let Ok((profile, transform)) = players.get(death.target) else {
            continue;
        };
        if profile.username == "cat" {
            requests.write(RespawnRequest {
                player: death.target,
                dimension: dimension.0,
                transform: transform.with_translation(transform.translation + DVec3::X * 8.0),
            });
        }
    }
}

fn give_kit(revived: On<Revived>, players: Query<&GameProfile>, mut commands: Commands) {
    if players
        .get(revived.player)
        .is_ok_and(|profile| profile.username == "cat")
    {
        commands
            .entity(revived.player)
            .give(one_of(Item::IronSword));
    }
}

fn one_of(item: Item) -> ItemStack {
    ItemStack::new(Kind(item.id().number()), Count::ONE)
}

fn open_chest_with_a_stack_on_the_cursor(world: &mut World, player: Entity) {
    let cursor = world
        .get::<PlayerHolders>(player)
        .expect("a player has holders")
        .cursor;
    let chest = world.spawn(Slots::new(27)).id();
    let mut commands = world.commands();
    commands.entity(cursor).give(one_of(Item::Feather));
    commands.entity(player).open_menu(
        MenuLayout::of(MenuType::Generic9x3).expect("a chest has a layout"),
        MenuParts::new([chest, player]).expect("a menu takes two parts"),
        MenuButtons::default(),
    );
    world.flush();
}

#[derive(Debug, PartialEq)]
enum LifePacket {
    ContainerClose,
    Kill,
    Respawn,
}

impl LifePacket {
    fn of(data: &PacketPayload) -> Option<Self> {
        match data {
            PacketPayload::ContainerClose(_) => Some(Self::ContainerClose),
            PacketPayload::PlayerCombatKill { .. } => Some(Self::Kill),
            PacketPayload::Respawn(_) => Some(Self::Respawn),
            _ => None,
        }
    }
}

struct Players {
    anchors: [Entity; 3],
}

impl Players {
    fn admit(server: &mut PlayServer) -> Self {
        let spots = [
            DVec3::new(8.5, 117.0, 8.5),
            DVec3::new(12.5, 117.0, 12.5),
            DVec3::new(40.5, 117.0, 8.5),
        ];
        let mut anchors = [Entity::PLACEHOLDER; 3];
        for (((anchor, position), name), seed) in
            anchors.iter_mut().zip(spots).zip(NAMES).zip(1u128..)
        {
            let arrival = Arrival {
                uuid: Uuid::from_u128(seed),
                name,
                position,
                view_distance: 2,
            };
            *anchor = host_app::admit(&mut server.app, server.dim, &arrival);
        }
        Self { anchors }
    }
}

fn command(server: &mut PlayServer, anchor: Entity, line: &str, arrived: Instant) {
    server.queue_arrived(
        anchor,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
        arrived,
    );
}

fn block(world: &mut World, pos: BlockPos) -> Option<BlockStateId> {
    let index = world
        .query_filtered::<&SectionIndex, With<Dimension>>()
        .single(world)
        .expect("the dimension has an index");
    index
        .blocks(SectionPos::from(pos))
        .map(|blocks| blocks.get_local(LocalPos::from(pos)))
}

fn build_platform(world: &mut World, stone: BlockStateId) {
    for x in -4..24 {
        for z in -4..24 {
            write_block(
                world,
                BlockPos::new(x, PLATFORM_Y, z),
                stone,
                BlockUpdateFlags::ALL,
            );
        }
    }
}

struct Stage {
    stone: BlockStateId,
    torch: BlockStateId,
    sand: BlockStateId,
    arrived: Instant,
}

impl Stage {
    fn script(&self, server: &mut PlayServer, players: &Players, wolf: Option<VarInt>, at: usize) {
        let [ann, bob, cat] = players.anchors;
        let run = |server: &mut PlayServer, anchor, line: &str| {
            command(server, anchor, line, self.arrived);
        };
        match at {
            2 => {
                for anchor in players.anchors {
                    server.queue_arrived(anchor, &ServerboundPlayerLoaded, self.arrived);
                }
            }
            35 => run(server, ann, "gamemode survival @a"),
            40 => {
                let (stone, torch) = (self.stone, self.torch);
                drop(server.at_tick_start(move |world| {
                    build_platform(world, stone);
                    write_block(world, TORCH, torch, BlockUpdateFlags::ALL);
                }));
            }
            45 => {
                run(server, ann, "summon minecraft:wolf 6.5 117 12.5");
                run(server, ann, "summon minecraft:pig 14.5 117 4.5");
                run(server, ann, "summon minecraft:pig 4.5 117 16.5");
                run(
                    server,
                    ann,
                    "summon minecraft:zombified_piglin 18.5 117 18.5",
                );
            }
            55 => run(
                server,
                ann,
                r#"summon minecraft:item 16.5 118 16.5 {Item:{id:"minecraft:stone",count:3}}"#,
            ),
            56 => {
                run(
                    server,
                    ann,
                    r#"summon minecraft:item 16.6 118 16.5 {Item:{id:"minecraft:stone",count:2}}"#,
                );
                run(
                    server,
                    ann,
                    r#"summon minecraft:item 12.5 118 12.5 {Item:{id:"minecraft:dirt",count:4}}"#,
                );
            }
            70 => server.queue_arrived(
                ann,
                &ServerboundPlayerAction {
                    action: PlayerAction::StartDestroyBlock,
                    pos: TORCH,
                    direction: Direction::Up,
                    sequence: VarInt(1),
                },
                self.arrived,
            ),
            75 => {
                let sand = self.sand;
                drop(server.at_tick_start(move |world| {
                    write_block(world, SAND_START, sand, BlockUpdateFlags::ALL);
                }));
            }
            80 => server.queue_arrived(
                ann,
                &ServerboundAttack {
                    entity_id: wolf.expect("the wolf is summoned"),
                },
                self.arrived,
            ),
            90 => run(
                server,
                ann,
                "damage @e[type=minecraft:wolf,limit=1] 1 minecraft:player_attack by @s",
            ),
            100 => run(server, ann, "kill @e[type=minecraft:pig,limit=1]"),
            110 => run(server, cat, "tp @s 200 117 8"),
            KILL_BOB => run(server, bob, "kill @s"),
            150 => server.queue_arrived(
                bob,
                &ServerboundClientCommand {
                    action: ClientCommandAction::PerformRespawn,
                },
                self.arrived,
            ),
            180 => run(server, ann, "tp @s 17.5 117 16.5"),
            190 => {
                drop(server.on_player(cat, |world, cat| {
                    world.commands().entity(cat).give(one_of(Item::IronIngot));
                    world.flush();
                }));
            }
            KILL_CAT => run(server, cat, "kill @s"),
            210 => drop(server.on_player(ann, open_chest_with_a_stack_on_the_cursor)),
            KILL_ANN => run(server, ann, "kill @s"),
            _ => {}
        }
    }
}

#[derive(Debug, PartialEq)]
struct Evidence {
    torch: Option<BlockStateId>,
    sand_start: Option<BlockStateId>,
    sand_rest: Option<BlockStateId>,
    mob_was_angry: bool,
    life_packets: [Vec<LifePacket>; 3],
    ann_held_before_death: Vec<StackValue>,
    ann_held: Vec<StackValue>,
    cat_held_before_death: Vec<StackValue>,
    cat_held: Vec<StackValue>,
    bob_held_before_death: Vec<StackValue>,
    on_the_ground: Vec<Item>,
}

fn held(world: &mut World, player: Entity) -> Vec<StackValue> {
    let slots = world.get::<Slots>(player).expect("a player has slots");
    slots
        .iter()
        .flatten()
        .map(|stack| read_stack_value(world, stack))
        .collect()
}

struct FinalScene {
    torch: Option<BlockStateId>,
    sand_start: Option<BlockStateId>,
    sand_rest: Option<BlockStateId>,
    ann_held: Vec<StackValue>,
    cat_held: Vec<StackValue>,
    on_the_ground: Vec<Item>,
}

impl FinalScene {
    fn of(world: &mut World, sessions: [PlayerSession; 3]) -> Self {
        let [ann, _, cat] = sessions.map(|session| player_of(world, session));
        let stacks = dropped(world);
        Self {
            torch: block(world, TORCH),
            sand_start: block(world, SAND_START),
            sand_rest: block(world, SAND_REST),
            ann_held: held(world, ann.expect("ann is in the world")),
            cat_held: held(world, cat.expect("cat is in the world")),
            on_the_ground: stacks.into_iter().map(|stack| stack.item).collect(),
        }
    }
}

struct Record {
    lines: Vec<String>,
    evidence: Evidence,
}

fn record(executor: DimensionExecutor) -> Record {
    let mut app = WorldServer {
        executor,
        blocks: BlockRules::Vanilla,
        default_op_level: 2,
        extend: |app| {
            app.add_dimension_plugin(InstantRespawnPlugin);
        },
        ..WorldServer::default()
    }
    .start();
    let label = label_of(&app, OVERWORLD);
    wait_for_generation(&mut app, label);
    let stage = Stage {
        stone: block_state(&app, "minecraft:stone"),
        torch: block_state(&app, "minecraft:torch"),
        sand: block_state(&app, "minecraft:sand"),
        arrived: Instant::now(),
    };
    let mut server = PlayServer::over(app, label);
    let players = Players::admit(&mut server);
    let sessions = players
        .anchors
        .map(|anchor| server.session_of(anchor).expect("the player has a session"));
    let mut lines: Vec<String> = Vec::new();
    let mut life_packets: [Vec<LifePacket>; 3] = Default::default();
    let mut mob_was_angry = false;
    let mut held_before_death: [Option<JobAnswer<Vec<StackValue>>>; 3] = Default::default();
    let mut wolf = None;
    let mut at_the_end = None;
    for at in 0..TICKS {
        for (dies_at, (anchor, before)) in [KILL_ANN, KILL_BOB, KILL_CAT]
            .into_iter()
            .zip(players.anchors.into_iter().zip(&mut held_before_death))
        {
            if at == dies_at {
                *before = Some(server.on_player(anchor, held));
            }
        }
        stage.script(&mut server, &players, wolf, at);
        let mobs = server.at_tick_end_in(label, |world| {
            let wolf = mobs_in(world)
                .into_iter()
                .find(|mob| mob.entity_type == EntityType::Wolf)
                .map(|wolf| VarInt(wire_id(wolf.id).0));
            (world.query::<&Anger>().iter(world).next().is_some(), wolf)
        });
        if at + 1 == TICKS {
            at_the_end =
                Some(server.at_tick_end_in(label, move |world| FinalScene::of(world, sessions)));
        }
        let packets = host_app::tick(&mut server.app);
        for packet in packets
            .iter()
            .filter(|packet| matches!(packet.target, PacketTarget::AllInDim(_)))
        {
            lines.push(format!("tick {at} dimension: {:?}", packet.data));
        }
        for ((name, session), life) in NAMES.into_iter().zip(sessions).zip(&mut life_packets) {
            for data in sent_to(session, packets.clone()) {
                life.extend(LifePacket::of(&data));
                lines.push(format!("tick {at} {name}: {data:?}"));
            }
        }
        let (angry, summoned) = mobs.take().expect("the dimension ran its tick");
        mob_was_angry |= angry;
        wolf = summoned;
    }
    let scene = at_the_end
        .and_then(JobAnswer::take)
        .expect("the dimension ran its last tick");
    let [
        ann_held_before_death,
        bob_held_before_death,
        cat_held_before_death,
    ] = held_before_death.map(|held| {
        held.and_then(JobAnswer::take)
            .expect("the player was alive before its death")
    });
    let evidence = Evidence {
        torch: scene.torch,
        sand_start: scene.sand_start,
        sand_rest: scene.sand_rest,
        mob_was_angry,
        life_packets,
        ann_held_before_death,
        ann_held: scene.ann_held,
        cat_held_before_death,
        cat_held: scene.cat_held,
        bob_held_before_death,
        on_the_ground: scene.on_the_ground,
    };
    Record { lines, evidence }
}

fn assert_same(left: &[String], right: &[String]) {
    let at = left
        .iter()
        .zip(right)
        .position(|(left, right)| left != right)
        .unwrap_or(left.len().min(right.len()));
    let line = |lines: &[String]| {
        lines
            .get(at)
            .map_or("<end of the record>", String::as_str)
            .chars()
            .take(400)
            .collect::<String>()
    };
    assert!(
        left == right,
        "the records differ first at line {at}\n  first: {}\n second: {}",
        line(left),
        line(right)
    );
}

fn expected_evidence() -> Evidence {
    let sand = crate::support::standalone_corpus()
        .0
        .default_state("minecraft:sand")
        .expect("sand is declared");
    Evidence {
        torch: Some(BlockStateId::AIR),
        sand_start: Some(BlockStateId::AIR),
        sand_rest: Some(sand),
        mob_was_angry: true,
        life_packets: [
            vec![LifePacket::ContainerClose, LifePacket::Kill],
            vec![LifePacket::Kill, LifePacket::Respawn],
            vec![LifePacket::Kill, LifePacket::Respawn],
        ],
        ann_held_before_death: vec![StackValue {
            item: Item::Stone,
            count: 5,
        }],
        ann_held: Vec::new(),
        cat_held_before_death: vec![StackValue {
            item: Item::IronIngot,
            count: 1,
        }],
        cat_held: vec![StackValue {
            item: Item::IronSword,
            count: 1,
        }],
        bob_held_before_death: vec![StackValue {
            item: Item::Dirt,
            count: 4,
        }],
        on_the_ground: vec![
            Item::Stone,
            Item::Dirt,
            Item::Torch,
            Item::IronIngot,
            Item::Feather,
            Item::Porkchop,
        ],
    }
}

#[test]
fn the_packets_and_tile_events_of_a_tick_do_not_depend_on_the_executor() {
    let single = record(DimensionExecutor::Single);
    assert_eq!(
        single.evidence,
        expected_evidence(),
        "the scene did not do what the record is for"
    );
    let multi = record(DimensionExecutor::Multi);
    assert_same(&single.lines, &multi.lines);
    assert_eq!(single.evidence, multi.evidence);
}

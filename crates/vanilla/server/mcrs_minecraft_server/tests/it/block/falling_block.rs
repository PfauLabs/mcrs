use crate::support::write_block;
use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_engine_block_update::FallRequest;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension};
use mcrs_minecraft_engine_host::WorldClockHostPlugin;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_section::SectionIndex;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::table::game_clientbound::ClientboundGamePacket as BasePacket;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{PositionPath, VecDelta};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityPhysicsPlugin, VanillaFallingBlockPlugin,
};
use mcrs_minecraft_vanilla_falling_block::{FallingBlockSet, PendingFall};
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

use crate::command::commands::land_stone_column;
use crate::host_app::{self, PlayServer};
use crate::packet_viewer::PacketViewer;

const VIEWER: Uuid = Uuid::from_u128(1);

#[derive(Debug, PartialEq)]
enum Path {
    Linear,
    Stepped,
}

#[derive(Debug, PartialEq)]
enum Seen {
    Delimiter,
    Add {
        id: i32,
        kind: EntityType,
        data: i32,
        position: DVec3,
        velocity: DVec3,
    },
    Motion {
        id: i32,
        velocity: DVec3,
    },
    Move {
        id: i32,
        path: Path,
    },
    Remove {
        ids: Vec<i32>,
    },
}

impl Seen {
    fn names(&self, entity: i32) -> bool {
        match self {
            Seen::Delimiter => false,
            Seen::Add { id, .. } | Seen::Motion { id, .. } | Seen::Move { id, .. } => *id == entity,
            Seen::Remove { ids } => ids.contains(&entity),
        }
    }
}

struct Viewer {
    packets: PacketViewer,
    seen: Vec<Seen>,
}

impl Viewer {
    fn new() -> Self {
        Self {
            packets: PacketViewer::new(),
            seen: Vec::new(),
        }
    }

    fn receive(&mut self, payloads: Vec<PacketPayload>) {
        let replicated = payloads
            .into_iter()
            .filter(|data| matches!(data, PacketPayload::Replication(_)));
        self.packets
            .receive(replicated, |packet| self.seen.extend(Seen::of(packet)));
    }
}

impl Seen {
    fn of(packet: ClientboundGamePacket<'_>) -> Option<Self> {
        Some(match packet {
            ClientboundGamePacket::Base(BasePacket::ClientboundBundleDelimiter(_)) => {
                Seen::Delimiter
            }
            ClientboundGamePacket::ClientboundAddEntity(add) => Seen::Add {
                id: add.id.0,
                kind: add.kind,
                data: add.data.0,
                position: add.pos,
                velocity: add.movement.0,
            },
            ClientboundGamePacket::ClientboundSetEntityMotion(motion) => Seen::Motion {
                id: motion.entity_id.0,
                velocity: motion.velocity.0,
            },
            ClientboundGamePacket::ClientboundMoveEntityPos(step) => Seen::Move {
                id: step.entity_id.0,
                path: match step.delta {
                    VecDelta::Linear(_) => Path::Linear,
                    VecDelta::Stepped { .. } => Path::Stepped,
                },
            },
            ClientboundGamePacket::ClientboundEntityPositionSync(sync) => Seen::Move {
                id: sync.entity_id.0,
                path: match sync.position {
                    PositionPath::Linear(_) => Path::Linear,
                    PositionPath::Stepped { .. } => Path::Stepped,
                },
            },
            ClientboundGamePacket::ClientboundRemoveEntities(remove) => Seen::Remove {
                ids: remove.entity_ids.iter().map(|id| id.0).collect(),
            },
            _ => return None,
        })
    }
}

fn block_at(world: &mut World, pos: BlockPos) -> Option<BlockStateId> {
    let index = world
        .query_filtered::<&SectionIndex, With<Dimension>>()
        .single(world)
        .unwrap();
    index
        .blocks(SectionPos::from(pos))
        .map(|blocks| blocks.get_local(LocalPos::from(pos)))
}

fn falling_block_add(seen: &[Seen], start: DVec3) -> usize {
    let found = seen.iter().enumerate().find_map(|(at, seen)| match *seen {
        Seen::Add {
            kind: EntityType::FallingBlock,
            position,
            velocity,
            ..
        } => Some((at, position, velocity)),
        _ => None,
    });
    let Some((add, position, velocity)) = found else {
        panic!("a falling block is added: {seen:#?}");
    };
    assert_eq!(
        (position, velocity),
        (start, DVec3::ZERO),
        "FBK-SPN-002: the add carries the start and no velocity: {seen:#?}"
    );
    add
}

#[test]
fn fbk_net_001_requested_sand_falls_to_a_viewer_and_lands_on_the_floor() {
    let mut app = host_app::make_host_app();
    app.add_plugins(VanillaEntityPhysicsPlugin);
    app.add_plugins(VanillaFallingBlockPlugin);
    let mut server = PlayServer::start(app, &[], 0);
    server.at_tick_start(|world| land_stone_column(world, 0, 0));
    let (viewer_anchor, _) = server.join(VIEWER, "viewer");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(viewer_anchor, 2));

    let sand = crate::support::standalone_corpus()
        .0
        .default_state("minecraft:sand")
        .unwrap();
    let start = BlockPos::new(4, 100, 4);
    server.at_tick_start(move |world| {
        write_block(world, start, sand, BlockUpdateFlags::all());
    });
    let (sent, standing) = server.ticks_to(viewer_anchor, 2, move |world| block_at(world, start));
    viewer.receive(sent);
    assert_eq!(standing, Some(sand), "the sand stands");

    server.at_tick_start(move |world| {
        world
            .resource_mut::<Messages<FallRequest>>()
            .write(FallRequest {
                pos: start,
                state: sand,
            });
    });
    let (sent, [left, landed]) = server.ticks_to(viewer_anchor, 100, move |world| {
        [start, BlockPos::new(4, 64, 4)].map(|pos| block_at(world, pos))
    });
    viewer.receive(sent);

    let seen = &viewer.seen;
    let add = falling_block_add(seen, start.bottom_centre());
    let Seen::Add { id, data, .. } = seen[add] else {
        unreachable!("the position finds an add");
    };
    assert_eq!(
        data,
        i32::from(sand.number()),
        "the add carries the state of sand: {seen:#?}"
    );
    let bundle_end = if add > 0 && seen[add - 1] == Seen::Delimiter {
        seen[add..]
            .iter()
            .position(|seen| *seen == Seen::Delimiter)
            .map_or(seen.len(), |end| add + end)
    } else {
        add + 1
    };
    assert!(
        !seen[add..bundle_end]
            .iter()
            .any(|seen| matches!(seen, Seen::Motion { .. })),
        "the spawn bundle has no motion: {seen:#?}"
    );
    let after = &seen[bundle_end..];
    assert!(
        after
            .iter()
            .any(|seen| matches!(seen, Seen::Motion { id: of, velocity } if *of == id && velocity.y < 0.0)),
        "a downward motion follows the add: {seen:#?}"
    );
    assert!(
        after
            .iter()
            .any(|seen| matches!(seen, Seen::Move { id: of, .. } if *of == id)),
        "the falling block moves: {seen:#?}"
    );
    assert!(
        !after
            .iter()
            .any(|seen| matches!(seen, Seen::Move { id: of, path: Path::Stepped } if *of == id)),
        "each move is linear: {seen:#?}"
    );
    let Some(removed) = after
        .iter()
        .position(|seen| matches!(seen, Seen::Remove { ids } if ids.contains(&id)))
    else {
        panic!("the landed falling block is removed: {seen:#?}");
    };
    assert!(
        !after[removed + 1..].iter().any(|seen| seen.names(id)),
        "nothing follows the removal: {seen:#?}"
    );

    assert_eq!(
        left,
        Some(BlockStateId::AIR),
        "the start holds the leftover"
    );
    assert_eq!(landed, Some(sand), "the sand lands on the stone");
}

const CANCELLED_X: i32 = 11;
const FLOOR_Y: i32 = 64;

struct Column {
    x: i32,
    support: Option<i32>,
    placed: &'static [i32],
    rest: &'static [i32],
}

const COLUMNS: [Column; 4] = [
    Column {
        x: 2,
        support: None,
        placed: &[80],
        rest: &[FLOOR_Y],
    },
    Column {
        x: 5,
        support: None,
        placed: &[FLOOR_Y],
        rest: &[FLOOR_Y],
    },
    Column {
        x: 8,
        support: Some(70),
        placed: &[71, 72, 73],
        rest: &[FLOOR_Y, FLOOR_Y + 1, FLOOR_Y + 2],
    },
    Column {
        x: CANCELLED_X,
        support: None,
        placed: &[80],
        rest: &[80],
    },
];

#[derive(Clone, Copy)]
struct CancelOneColumn;

impl Plugin for CancelOneColumn {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            cancel_one_column.in_set(FallingBlockSet::StartReview),
        );
    }
}

fn cancel_one_column(mut commands: Commands, pending: Query<(Entity, &PendingFall)>) {
    for (entity, pending) in &pending {
        if pending.start.falling_block.start.x == CANCELLED_X {
            commands.entity(entity).despawn();
        }
    }
}

#[test]
fn fbk_trg_003_placed_sand_falls_when_the_block_below_is_free() {
    let mut app = host_app::make_host_app();
    app.add_plugins((WorldClockPlugin, WorldClockHostPlugin));
    app.add_plugins(VanillaBlocksPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    app.add_plugins(VanillaFallingBlockPlugin);
    app.add_dimension_plugin(CancelOneColumn);
    let mut server = PlayServer::start(app, &[], 0);
    server.at_tick_start(|world| land_stone_column(world, 0, 0));
    server.join(VIEWER, "viewer");
    server.ticks_all(2);

    let blocks = &crate::support::standalone_corpus().0;
    let sand = blocks.default_state("minecraft:sand").unwrap();
    let stone = blocks.default_state("minecraft:stone").unwrap();
    let at = |column: &Column, y| BlockPos::new(column.x, y, 4);
    server.at_tick_start(move |world| {
        for column in &COLUMNS {
            if let Some(y) = column.support {
                write_block(world, at(column, y), stone, BlockUpdateFlags::ALL);
            }
            for &y in column.placed {
                write_block(world, at(column, y), sand, BlockUpdateFlags::ALL);
            }
        }
    });
    let (_, standing) = server.ticks_all_to(10, move |world| {
        COLUMNS
            .iter()
            .filter(|column| column.support.is_some())
            .map(|column| block_at(world, at(column, column.placed[0])))
            .collect::<Vec<_>>()
    });
    assert_eq!(standing, [Some(sand)], "the sand stands on its support");
    server.at_tick_start(move |world| {
        for column in &COLUMNS {
            if let Some(y) = column.support {
                let air = BlockStateId::AIR;
                write_block(world, at(column, y), air, BlockUpdateFlags::ALL);
            }
        }
    });
    let (_, rests) = server.ticks_all_to(120, move |world| {
        COLUMNS.each_ref().map(|column| {
            (FLOOR_Y..=90)
                .filter(|&y| block_at(world, at(column, y)) == Some(sand))
                .collect::<Vec<i32>>()
        })
    });

    for (column, rest) in COLUMNS.iter().zip(rests) {
        assert_eq!(rest, column.rest, "the column at x = {}", column.x);
    }
}

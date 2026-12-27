use crate::support::write_block;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_section::SectionIndex;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::table::game_clientbound::ClientboundGamePacket as BasePacket;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{PositionPath, VecDelta};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaFallingBlockPlugin};
use mcrs_minecraft_vanilla_falling_block::FallRequest;
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

use crate::command::commands::load_stone_column;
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

fn block_at(server: &mut PlayServer, pos: BlockPos) -> Option<BlockStateId> {
    let world = server.world();
    let index = world
        .query_filtered::<&SectionIndex, With<Dimension>>()
        .single(world)
        .unwrap();
    index
        .blocks(SectionPos::from(pos))
        .map(|blocks| blocks.get(LocalPos::from(pos)))
}

fn place(server: &mut PlayServer, pos: BlockPos, state: BlockStateId) {
    write_block(server.world(), pos, state, BlockUpdateFlags::all());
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
    load_stone_column(&mut server);
    let (viewer_anchor, _) = server.join(VIEWER, "viewer");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(viewer_anchor, 2));

    let sand = crate::support::standalone_corpus()
        .0
        .default_state("minecraft:sand")
        .unwrap();
    let start = BlockPos::new(4, 100, 4);
    place(&mut server, start, sand);
    viewer.receive(server.ticks(viewer_anchor, 2));
    assert_eq!(block_at(&mut server, start), Some(sand), "the sand stands");

    server
        .world()
        .resource_mut::<Messages<FallRequest>>()
        .write(FallRequest {
            pos: start,
            state: sand,
        });
    viewer.receive(server.ticks(viewer_anchor, 100));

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
        block_at(&mut server, start),
        Some(BlockStateId::AIR),
        "the start holds the leftover"
    );
    assert_eq!(
        block_at(&mut server, BlockPos::new(4, 64, 4)),
        Some(sand),
        "the sand lands on the stone"
    );
}

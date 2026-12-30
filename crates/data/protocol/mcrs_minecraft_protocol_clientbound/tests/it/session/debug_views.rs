use mcrs_minecraft_debug_value::{
    DebugGoal, DebugGoals, DebugPath, DebugType, DebugUpdate, DebugValue, GoalName, PathCountdown,
    PathNode, PathRoute,
};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDebugEntityValue;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundDebugSubscriptionRequest;
use mcrs_minecraft_wire::{Bounded, Decode, Encode, VarInt};
use mcrs_voxel::BlockPos;

fn path() -> DebugValue {
    let node = |x| PathNode {
        x,
        y: -60,
        z: 6,
        kind: VarInt(2),
        ..PathNode::default()
    };
    DebugValue::Path(DebugPath {
        route: PathRoute {
            reached: true,
            next: 1,
            target: BlockPos::new(4, -60, 6),
            nodes: vec![node(3), node(4)],
            open: Vec::new(),
            closed: Vec::new(),
            targets: vec![PathNode::target(BlockPos::new(4, -60, 6))],
            waypoint_distance: 0.45,
        },
        countdown: PathCountdown(VarInt(100)),
    })
}

fn goals() -> DebugValue {
    DebugValue::Goals(DebugGoals(vec![DebugGoal {
        priority: VarInt(5),
        running: true,
        name: GoalName::from("minecraft:stroll"),
    }]))
}

#[test]
fn dbgv_val_001_pth_008_gol_001_the_entity_values_have_the_bytes_of_the_specification() {
    let path_bytes: &[&[u8]] = &[
        &[7, 5, 1],
        &[1],
        &[0, 0, 0, 1],
        &[0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x6f, 0xc4],
        &[2],
        &[
            0, 0, 0, 3, 0xff, 0xff, 0xff, 0xc4, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0,
            0,
        ],
        &[
            0, 0, 0, 4, 0xff, 0xff, 0xff, 0xc4, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0,
            0,
        ],
        &[0],
        &[0],
        &[1],
        &[
            0, 0, 0, 4, 0xff, 0xff, 0xff, 0xc4, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0,
        ],
        &[0x3e, 0xe6, 0x66, 0x66],
        &[0x64],
    ];
    let goal_bytes: &[&[u8]] = &[&[7, 4, 1, 1, 5, 1, 0x10], b"minecraft:stroll"];
    for (update, bytes) in [
        (DebugUpdate::Set(path()), path_bytes.concat()),
        (DebugUpdate::Set(goals()), goal_bytes.concat()),
        (DebugUpdate::Clear(DebugType::EntityPaths), vec![7, 5, 0]),
        (DebugUpdate::Clear(DebugType::GoalSelectors), vec![7, 4, 0]),
    ] {
        let packet = ClientboundDebugEntityValue {
            entity_id: VarInt(7),
            update,
        };
        let mut encoded = Vec::new();
        packet.encode(&mut encoded).unwrap();
        assert_eq!(encoded, bytes, "{packet:?}");
    }
}

#[test]
fn dbgv_sub_002_a_request_has_at_most_32_ids_of_the_registry() {
    let request = |count: u8, id: u8| {
        let mut body = vec![count];
        body.extend((0..count).map(|_| id));
        body
    };
    let full = ServerboundDebugSubscriptionRequest {
        types: Bounded(vec![DebugType::EntityPaths; 32]),
    };
    for (case, body, expected) in [
        ("32 equal ids", request(32, 5), Some(full)),
        ("33 ids", request(33, 5), None),
        ("an id outside the registry", request(1, 16), None),
    ] {
        let decoded = ServerboundDebugSubscriptionRequest::decode(&mut body.as_slice());
        assert_eq!(decoded.ok(), expected, "{case}");
    }
}

use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundEntityPositionSync, ClientboundRemoveEntities,
    ClientboundTeleportEntity, VecDelta,
};

pub enum EntityEvent<'a> {
    Login {
        client: &'a str,
        player_id: i32,
    },
    AddEntity {
        packet: &'a ClientboundAddEntity,
    },
    RemoveEntities {
        packet: &'a ClientboundRemoveEntities,
    },
    Teleport {
        packet: &'a ClientboundTeleportEntity,
    },
    PositionSync {
        packet: &'a ClientboundEntityPositionSync,
    },
    MoveDelta {
        entity_id: i32,
        delta: &'a VecDelta,
    },
    ClearWorld,
}

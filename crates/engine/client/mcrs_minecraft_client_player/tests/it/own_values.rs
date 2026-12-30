use bevy::math::DVec3;
use mcrs_minecraft_client_session_fixtures::{OWN_PLAYER, spawn_info};
use mcrs_minecraft_entity_value::FrozenTicks;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::TICKS_FROZEN;

use crate::support::session;

#[test]
fn the_values_of_the_own_player_end_with_its_life_unless_the_respawn_keeps_them() {
    let sent = FrozenTicks(140);
    for (data_to_keep, expected) in [
        (KeptPlayerData::new(), FrozenTicks::default()),
        (KeptPlayerData::new().with_entity_data(true), sent),
    ] {
        let respawn = |data_to_keep| ClientboundRespawn {
            player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
            data_to_keep,
        };
        let mut session = session(DVec3::ZERO);
        session.receive(respawn(KeptPlayerData::new())).unwrap();
        session
            .receive(ClientboundSetEntityData {
                entity_id: VarInt(OWN_PLAYER),
                metadata: Metadata(vec![MetadataEntry {
                    index: TICKS_FROZEN,
                    value: MetaDataValue::VarInt(VarInt(140)),
                }]),
            })
            .unwrap();
        let held = |session: &mcrs_minecraft_client_session_fixtures::TestSession| {
            session.app.world().get(session.player).copied()
        };
        assert_eq!(held(&session), Some(sent));
        session.receive(respawn(data_to_keep)).unwrap();
        assert_eq!(held(&session), Some(expected), "{data_to_keep:?}");
    }
}

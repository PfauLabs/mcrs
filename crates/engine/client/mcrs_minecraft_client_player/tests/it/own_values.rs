use bevy::math::DVec3;
use mcrs_minecraft_client_session_fixtures::{OWN_PLAYER, spawn_info};
use mcrs_minecraft_entity_value::{
    FallFlying, FrozenTicks, Invisible, NameVisible, SleepingPosition, SpinAttacking, UsingItem,
};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRespawn, ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    LIVING_FLAG_SPIN_ATTACK, LIVING_FLAG_USING_ITEM, LIVING_FLAGS, NAME_VISIBLE,
    SHARED_FLAG_FALL_FLYING, SHARED_FLAG_INVISIBLE, SHARED_FLAGS, SLEEPING_POSITION, TICKS_FROZEN,
};
use mcrs_voxel::BlockPos;

use crate::support::session;

#[test]
fn the_values_of_the_own_player_end_with_its_life_unless_the_respawn_keeps_them() {
    let flags = LIVING_FLAG_USING_ITEM | LIVING_FLAG_SPIN_ATTACK;
    let bed = BlockPos::new(1, 2, 3);
    let shared = SHARED_FLAG_INVISIBLE | SHARED_FLAG_FALL_FLYING;
    let sent = (
        Invisible(true),
        FallFlying(true),
        NameVisible(true),
        FrozenTicks(140),
        UsingItem(true),
        SpinAttacking(true),
        SleepingPosition(Some(bed)),
    );
    for (data_to_keep, expected) in [
        (KeptPlayerData::new(), <_>::default()),
        (KeptPlayerData::new().with_entity_data(true), sent),
    ] {
        let respawn = |data_to_keep| ClientboundRespawn {
            player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
            data_to_keep,
        };
        let mut session = session(DVec3::ZERO);
        session.receive(respawn(KeptPlayerData::new())).unwrap();
        let entries = [
            (SHARED_FLAGS, MetaDataValue::Byte(shared.cast_signed())),
            (NAME_VISIBLE, MetaDataValue::Boolean(true)),
            (TICKS_FROZEN, MetaDataValue::VarInt(VarInt(140))),
            (LIVING_FLAGS, MetaDataValue::Byte(flags.cast_signed())),
            (
                SLEEPING_POSITION,
                MetaDataValue::OptionalBlockPos(Some(bed)),
            ),
        ];
        session
            .receive(ClientboundSetEntityData {
                entity_id: VarInt(OWN_PLAYER),
                metadata: Metadata(
                    entries
                        .map(|(index, value)| MetadataEntry { index, value })
                        .into(),
                ),
            })
            .unwrap();
        let held = |session: &mcrs_minecraft_client_session_fixtures::TestSession| {
            let player = session.app.world().entity(session.player);
            player
                .get_components::<(
                    &Invisible,
                    &FallFlying,
                    &NameVisible,
                    &FrozenTicks,
                    &UsingItem,
                    &SpinAttacking,
                    &SleepingPosition,
                )>()
                .map(
                    |(invisible, flying, visible, frozen, using, spinning, sleeping)| {
                        (
                            *invisible, *flying, *visible, *frozen, *using, *spinning, *sleeping,
                        )
                    },
                )
                .unwrap()
        };
        assert_eq!(held(&session), sent);
        session.receive(respawn(data_to_keep)).unwrap();
        assert_eq!(held(&session), expected, "{data_to_keep:?}");
    }
}

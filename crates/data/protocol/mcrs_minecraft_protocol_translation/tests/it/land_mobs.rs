use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation::Hop;
use mcrs_minecraft_protocol_translation_core::Settings;

use crate::pipeline::{Pipeline, packet, registry_id, spawn, var_int};

const MOB: i32 = 11;
const TYPE_OFFSET: usize = 17;

const LAND_MOBS: [EntityType; 12] = [
    EntityType::Zombie,
    EntityType::Husk,
    EntityType::Drowned,
    EntityType::Skeleton,
    EntityType::Stray,
    EntityType::Spider,
    EntityType::CaveSpider,
    EntityType::Creeper,
    EntityType::Mooshroom,
    EntityType::PolarBear,
    EntityType::Villager,
    EntityType::IronGolem,
];

#[test]
fn trk_data_009_the_spawn_bundle_of_each_land_mob_reaches_each_older_protocol() {
    let health = [
        var_int(MOB),
        vec![9, 3],
        20.0_f32.to_be_bytes().to_vec(),
        vec![0xFF],
    ]
    .concat();
    for hop in [
        Hop::V777,
        Hop::V776,
        Hop::V775,
        Hop::V774,
        Hop::V773,
        Hop::V772,
        Hop::V771,
        Hop::V770,
        Hop::V769,
    ] {
        let protocol = hop.profile().unwrap().protocol();
        for kind in LAND_MOBS {
            let mut pipeline =
                Pipeline::play(hop.route(), hop.session(Settings::default()).unwrap());
            pipeline.pump(&packet(
                clientbound_v778::play_clientbound::ADD_ENTITY,
                &spawn(MOB, kind),
            ));
            let [(_, add)] = pipeline.sent().try_into().unwrap();
            let older = var_int(registry_id(
                protocol,
                "minecraft:entity_type",
                kind.as_static_str(),
            ));
            assert!(
                add[TYPE_OFFSET..].starts_with(&older),
                "{protocol} {kind:?}: {add:?}"
            );
            pipeline.pump(&packet(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                &health,
            ));
            let [(_, data)] = pipeline.sent().try_into().unwrap();
            assert_eq!(data, health, "{protocol} {kind:?}");
            assert_eq!(pipeline.dropped(), 0, "{protocol} {kind:?}");
        }
    }
}

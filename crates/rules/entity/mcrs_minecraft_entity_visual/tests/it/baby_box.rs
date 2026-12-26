use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, SyncedData};
use mcrs_minecraft_pose::Dimensions;
use uuid::Uuid;

#[test]
fn cents_ride_010_a_baby_of_a_kind_has_the_baby_box_of_its_type() {
    let baby = SyncedData {
        baby: true,
        ..SyncedData::default()
    };
    for (kind, width, height, eye_height) in [
        (EntityType::Zombie, 0.49, 0.98, 0.775),
        (EntityType::Husk, 0.49, 0.98, 0.825),
        (EntityType::Drowned, 0.49, 0.98, 0.775),
        (EntityType::ZombifiedPiglin, 0.49, 0.98, 0.78),
        (EntityType::Villager, 0.49, 0.98, 0.63),
        (EntityType::Mooshroom, 0.45, 0.7, 0.69),
        (EntityType::PolarBear, 0.7, 0.7, 0.34375),
        (EntityType::Chicken, 0.3, 0.4, 0.28125),
        (EntityType::Pig, 0.45, 0.45, 0.40625),
        (EntityType::Camel, 0.95, 1.4, 1.38),
        (EntityType::ArmorStand, 0.25, 0.9875, 0.9875),
        (EntityType::Fox, 0.6 * 0.6, 0.7 * 0.6, 0.34375),
        (EntityType::Horse, 1.396_484_4 * 0.7, 1.6 * 0.7, 1.52 * 0.7),
        (EntityType::Bee, 0.55 * 0.5, 0.5 * 0.5, 0.3 * 0.5),
    ] {
        let entity = ClientEntity {
            network_id: 1,
            uuid: Uuid::nil(),
            kind,
        };
        let expected = Dimensions::scalable(width, height).with_eye_height(eye_height);
        assert_eq!(entity.dimensions(&baby), expected, "{kind:?}");
    }
}

#[test]
fn cents_interp_005_each_type_has_the_interpolation_length_of_its_row() {
    let data = SyncedData::default();
    for (kind, length) in [
        (EntityType::Arrow, 0),
        (EntityType::FishingBobber, 3),
        (EntityType::Player, 3),
        (EntityType::Shulker, 0),
        (EntityType::Pig, 3),
        (EntityType::OakBoat, 3),
    ] {
        let entity = ClientEntity {
            network_id: 1,
            uuid: Uuid::nil(),
            kind,
        };
        assert_eq!(entity.interpolation_length(&data), length, "{kind:?}");
    }
}

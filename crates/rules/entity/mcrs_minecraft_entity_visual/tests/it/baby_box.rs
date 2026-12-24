use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, SyncedData};
use uuid::Uuid;

#[test]
fn cents_ride_010_a_baby_of_a_kind_has_the_baby_box_of_its_type() {
    let baby = SyncedData {
        baby: true,
        ..SyncedData::default()
    };
    for (kind, width, height) in [
        (EntityType::Zombie, 0.49, 0.98),
        (EntityType::Husk, 0.49, 0.98),
        (EntityType::Drowned, 0.49, 0.98),
        (EntityType::ZombifiedPiglin, 0.49, 0.98),
        (EntityType::Villager, 0.49, 0.98),
        (EntityType::Mooshroom, 0.45, 0.7),
        (EntityType::PolarBear, 0.7, 0.7),
        (EntityType::Chicken, 0.3, 0.4),
        (EntityType::Pig, 0.45, 0.45),
        (EntityType::ArmorStand, 0.25, 0.9875),
    ] {
        let entity = ClientEntity {
            network_id: 1,
            uuid: Uuid::nil(),
            kind,
        };
        let shown = entity
            .dimensions(&baby)
            .map(|size| (size.width, size.height));
        assert_eq!(shown, Some((width, height)), "{kind:?}");
    }
}

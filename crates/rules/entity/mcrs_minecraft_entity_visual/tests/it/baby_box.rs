use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    BodyData, BodyTicks, ClientEntity, InterpolationForm, SyncedData,
};
use mcrs_minecraft_pose::{Dimensions, Pose};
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
        assert_eq!(
            entity.dimensions(&baby, BodyTicks::default()),
            expected,
            "{kind:?}"
        );
    }
}

#[test]
fn cents_interp_005_each_type_has_the_form_and_the_length_of_its_row() {
    let data = SyncedData::default();
    for (kind, form) in [
        (EntityType::Arrow, InterpolationForm::None),
        (EntityType::FishingBobber, InterpolationForm::Linear(3)),
        (EntityType::Player, InterpolationForm::Path(3)),
        (EntityType::Shulker, InterpolationForm::None),
        (EntityType::Pig, InterpolationForm::Path(3)),
        (EntityType::OakBoat, InterpolationForm::Linear(3)),
    ] {
        let entity = ClientEntity {
            network_id: 1,
            uuid: Uuid::nil(),
            kind,
        };
        assert_eq!(entity.interpolation_form(&data), form, "{kind:?}");
    }
}

#[test]
fn cents_ride_009_the_state_and_the_pose_change_the_entity_box() {
    let slime = SyncedData {
        body: BodyData::Size(4),
        ..SyncedData::default()
    };
    let sleeping = SyncedData {
        pose: Pose::Sleeping,
        ..SyncedData::default()
    };
    for (kind, data, expected) in [
        (
            EntityType::Slime,
            slime,
            Dimensions::scalable(0.52 * 4.0, 0.52 * 4.0).with_eye_height(0.325 * 4.0),
        ),
        (
            EntityType::Villager,
            sleeping,
            Dimensions::fixed(0.2, 0.2).with_eye_height(0.2),
        ),
        (
            EntityType::Pig,
            SyncedData::default(),
            Dimensions::scalable(0.9, 0.9).with_eye_height(0.765),
        ),
    ] {
        let entity = ClientEntity {
            network_id: 1,
            uuid: Uuid::nil(),
            kind,
        };
        assert_eq!(
            entity.dimensions(&data, BodyTicks::default()),
            expected,
            "{kind:?}"
        );
    }
}

use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_mob::{EntityIndex, Mob};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::{BodyRotation, Transform};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MobLooks};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::Registered;
use mcrs_minecraft_resource_id::Id;
use serde_json::{Map, Value, json};

use crate::command::commands::load_stone_column;
use crate::mob::item_summon::{run, start};

const OPERATOR: Uuid = Uuid::from_u128(1);
const KEYS_WITHOUT_STATE: [&str; 4] = ["Age:", "InLove:", "EggLayTime:", "equipment:"];

fn fixture() -> Value {
    let path = std::fs::canonicalize("../../../..")
        .expect("the workspace")
        .join("docs/spec/fixtures/entity-rotation.json");
    let text = std::fs::read_to_string(path).expect("the fixture is read");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

fn fixture_rows() -> Vec<(String, Value)> {
    fixture()["summon_key"]
        .as_array()
        .expect("the rows")
        .iter()
        .map(|row| {
            let command = row["commands"][0].as_str().expect("a command");
            (command.to_owned(), row["values"].clone())
        })
        .filter(|(command, _)| !KEYS_WITHOUT_STATE.iter().any(|key| command.contains(key)))
        .collect()
}

fn rotation_rows() -> Vec<(String, Value)> {
    fixture()["load"]
        .as_array()
        .expect("the rows")
        .iter()
        .filter_map(|row| {
            let command = row["commands"][0].as_str().expect("a command");
            let angles = row["values"]
                .get("Rotation")?
                .as_array()
                .expect("two angles");
            let stated = angles.iter().all(|angle| angle != "random");
            (command.starts_with("summon pig ") && stated).then(|| {
                (
                    command.to_owned(),
                    json!({ "Rotation": angles, "head and body": [angles[0], angles[0]] }),
                )
            })
        })
        .collect()
}

fn name<R: Registered>(registries: &Registries, id: Id<R>) -> Value {
    let entries = registries.entries::<R>().expect("the registry is loaded");
    entries.name(id).expect("a name").to_string().into()
}

fn look_values(kind: EntityType, looks: &MobLooks, registries: &Registries) -> Map<String, Value> {
    let mut values = Map::new();
    values.insert("AgeLocked".into(), 0.into());
    if kind == EntityType::Sheep {
        values.insert("Color".into(), 0.into());
        values.insert("Sheared".into(), 0.into());
    } else {
        values.insert("variant".into(), "minecraft:temperate".into());
        values.insert("sound_variant".into(), "minecraft:classic".into());
    }
    for entry in &looks.type_entries {
        let (key, value) = match (entry.index, &entry.value) {
            (17, MetaDataValue::Boolean(locked)) => ("AgeLocked", u8::from(*locked).into()),
            (18, MetaDataValue::Byte(wool)) => {
                values.insert("Sheared".into(), (wool >> 4).into());
                ("Color", (wool & 15).into())
            }
            (19, MetaDataValue::PigVariant(id)) => ("variant", name(registries, *id)),
            (18, MetaDataValue::CowVariant(id)) => ("variant", name(registries, *id)),
            (18, MetaDataValue::ChickenVariant(id)) => ("variant", name(registries, *id)),
            (20, MetaDataValue::PigSoundVariant(id)) => ("sound_variant", name(registries, *id)),
            (19, MetaDataValue::CowSoundVariant(id)) => ("sound_variant", name(registries, *id)),
            (19, MetaDataValue::ChickenSoundVariant(id)) => {
                ("sound_variant", name(registries, *id))
            }
            other => panic!("an entry of another type: {other:?}"),
        };
        values.insert(key.into(), value);
    }
    values
}

fn values_of(world: &World, uuid: u128) -> Map<String, Value> {
    let entity = (world.resource::<EntityIndex>())
        .get(EntityUuid::from_u128(uuid))
        .expect("the mob is in the world");
    let mob = world.entity(entity);
    let (kind, looks, placed, body) = mob
        .get_components::<(&EntityType, &Mob, &Transform, &BodyRotation)>()
        .expect("the components of a mob");
    let registries = world.resource::<CurrentRegistries>();
    let mut values = look_values(*kind, &looks.looks, registries);
    let still = mob.get::<NoAi>().is_some_and(|no_ai| no_ai.0);
    values.insert("NoAI".into(), still.then_some(1).into());
    let rotation = placed.rotation;
    values.insert("Rotation".into(), json!([rotation.yaw(), rotation.pitch()]));
    values.insert(
        "head and body".into(),
        json!([body.head_yaw, body.body_yaw]),
    );
    values
}

#[test]
fn trk_sum_005_each_key_sets_its_value_or_the_default() {
    let mut server = start();
    load_stone_column(&mut server);
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);

    for ((command, expected), uuid) in fixture_rows().into_iter().chain(rotation_rows()).zip(2..) {
        let line = command.replacen('{', &format!("{{UUID:[I;0,0,0,{uuid}],"), 1);
        assert_eq!(
            run(&mut server, operator, &line),
            "commands.summon.success",
            "{command}"
        );
        server.ticks(operator, 1);
        let found = values_of(server.world(), uuid);
        let expected = expected.as_object().expect("the values").iter();
        for (key, value) in expected {
            if let Some(found) = found.get(key) {
                assert_eq!(found, value, "{key} of {command}");
            }
        }
    }

    for line in [
        "summon pig 8 -60 8 {Color:1b}",
        "summon pig 8 -60 8 {Sheared:1b}",
        "summon pig 8 -60 8 {EggLayTime:5}",
        r#"summon sheep 8 -60 8 {variant:"cold"}"#,
        r#"summon sheep 8 -60 8 {sound_variant:"big"}"#,
        "summon zombified_piglin 8 -60 8 {AgeLocked:1b}",
        "summon pig 8 -60 8 {Glowing:1b}",
    ] {
        assert_eq!(
            run(&mut server, operator, line),
            "commands.summon.failed",
            "{line}"
        );
    }
}

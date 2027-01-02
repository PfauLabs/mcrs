use core::num::NonZeroI64;

use bevy_ecs::prelude::*;
use bevy_math::IVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{CustomName, Tags};
use mcrs_minecraft_falling_block::{AtLanding, Fall, ItemDrop};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_motion_state::{Age, BodyRotation, Transform, Velocity};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MobLooks};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::{CurrentRegistries, Named, Registries};
use mcrs_minecraft_resource::Registered;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::{TextContent, TranslateArg};
use mcrs_minecraft_vanilla_falling_block::Falling;
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, DeathTable};
use mcrs_minecraft_wire::Bounded;
use serde_json::{Map, Value, json};

use crate::host_app::PlayServer;
use crate::mob::item_summon::{reply_to_with, run, run_to};
use crate::mob::mob_loot::{Observing, start};
use crate::packet_viewer::PacketViewer;
use crate::support::{dropped, unwrapped};

const KEYS_WITHOUT_STATE: [&str; 4] = ["Age:", "InLove:", "EggLayTime:", "equipment:"];

const TICKS_OF_A_COMMAND: i32 = 2;

fn fixture() -> Value {
    let path = std::fs::canonicalize("../../../..")
        .expect("the workspace")
        .join("docs/spec/fixtures/entity-rotation.json");
    let text = std::fs::read_to_string(path).expect("the fixture is read");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

pub(crate) fn rows_of(array: &str) -> Vec<Value> {
    fixture()[array].as_array().expect("the rows").clone()
}

fn command_of(row: &Value) -> &str {
    row["commands"][0].as_str().expect("a command")
}

fn loads_here(row: &Value) -> bool {
    let command = command_of(row);
    let saves_no_lock = row["values"].get("AgeLocked").is_some_and(Value::is_null);
    !KEYS_WITHOUT_STATE.iter().any(|key| command.contains(key))
        && !(saves_no_lock && command.contains("AgeLocked:"))
}

fn value_rows() -> Vec<(String, Value)> {
    ["summon_key", "summon_type", "summon_loot", "summon_number"]
        .into_iter()
        .flat_map(rows_of)
        .filter(|row| row.get("values").is_some() && loads_here(row))
        .map(|row| {
            let command = command_of(&row).to_owned();
            let mut values = row["values"].clone();
            if command.contains("no_such_table") {
                values["DeathLootTable"] = "nothing".into();
            }
            (command, values)
        })
        .collect()
}

fn rotation_rows() -> Vec<(String, Value)> {
    rows_of("load")
        .iter()
        .filter_map(|row| {
            let command = command_of(row);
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
    let (variant, sound_variant) = match kind {
        EntityType::Pig | EntityType::Cow | EntityType::Chicken => {
            (Some("minecraft:temperate"), Some("minecraft:classic"))
        }
        EntityType::Cat => (Some("minecraft:black"), Some("minecraft:classic")),
        EntityType::Wolf => (Some("minecraft:pale"), Some("minecraft:classic")),
        EntityType::Frog => (Some("minecraft:temperate"), None),
        _ => (None, None),
    };
    let ageable = !matches!(
        kind,
        EntityType::Frog | EntityType::ZombifiedPiglin | EntityType::Warden
    );
    let mut values = Map::new();
    values.insert("AgeLocked".into(), ageable.then_some(0).into());
    values.insert("variant".into(), variant.into());
    values.insert("sound_variant".into(), sound_variant.into());
    if kind == EntityType::Sheep {
        values.insert("Color".into(), 0.into());
        values.insert("Sheared".into(), 0.into());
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
    let (kind, placed, body) = mob
        .get_components::<(&EntityType, &Transform, &BodyRotation)>()
        .expect("the components of a mob");
    let registries = world.resource::<CurrentRegistries>();
    let looks = mob.get::<MobLooks>().cloned().unwrap_or_default();
    let mut values = look_values(*kind, &looks, registries);
    let still = mob.get::<NoAi>().is_some_and(|no_ai| no_ai.0);
    values.insert("NoAI".into(), still.then_some(1).into());
    let rotation = placed.rotation;
    values.insert("Rotation".into(), json!([rotation.yaw(), rotation.pitch()]));
    values.insert(
        "head and body".into(),
        json!([body.head_yaw, body.body_yaw]),
    );
    let loot = mob.get::<DeathLootTable>().copied().unwrap_or_default();
    let table = match loot.table {
        DeathTable::OfKind => Value::Null,
        DeathTable::Table(id) => name(registries, id),
        DeathTable::Nothing => "nothing".into(),
    };
    values.insert("DeathLootTable".into(), table);
    values.insert(
        "DeathLootTableSeed".into(),
        loot.seed.map(NonZeroI64::get).into(),
    );
    values
}

fn a_death_drops_what_the_loot_keys_select(server: &mut PlayServer, operator: Entity) {
    let rows = rows_of("summon_loot");
    for (row, number) in rows
        .iter()
        .filter(|row| row.get("drops").is_some())
        .zip(0..)
    {
        let tag = format!("loot{number}");
        let summon = command_of(row).replace(r#"["t"]"#, &format!(r#"["{tag}"]"#));
        let damage = row["commands"][1].as_str().expect("a damage command");
        let damage = damage.replace("tag=t,", &format!("tag={tag},"));
        assert_eq!(run(server, operator, &summon), "commands.summon.success");
        server.ticks(operator, 2);
        run(server, operator, &damage);
        let (_, stacks) = server.ticks_to(operator, 2, dropped);

        let mut expected = row["drops"].as_array().expect("the drops").clone();
        let random = expected.iter().any(|drop| drop["count"] == "random");
        let mut found: Vec<Value> = stacks
            .into_iter()
            .map(|stack| {
                let count = if random {
                    "random".into()
                } else {
                    Value::from(stack.count)
                };
                json!({ "id": stack.item.location().to_string(), "count": count })
            })
            .collect();
        for drops in [&mut expected, &mut found] {
            drops.sort_by_key(Value::to_string);
        }
        assert_eq!(found, expected, "{}", command_of(row));
        if !found.is_empty() {
            run(server, operator, "kill @e[type=item]");
        }
    }
}

struct FallingBlockRow {
    keys: &'static str,
    fall: Fall,
    block: &'static str,
    age: i32,
}

fn falling_block_rows(blocks: &Blocks) -> Vec<FallingBlockRow> {
    let state = |block: &str, property: &str, value: &str| {
        let block = blocks.block(block).expect("a block");
        block
            .with_text(block.default_state_id, property, value)
            .expect("the block has the property")
    };
    let default_of = |block: &str| blocks.default_state(block).expect("a block");
    let default = Fall {
        carried: default_of("minecraft:sand"),
        item_drop: ItemDrop::Allowed,
        at_landing: AtLanding::Settle,
        start: IVec3::ZERO,
    };
    let sand = |keys, fall, age| FallingBlockRow {
        keys,
        fall,
        block: "sand",
        age,
    };
    let carries = |keys, block, carried| FallingBlockRow {
        keys,
        fall: Fall { carried, ..default },
        block,
        age: 0,
    };
    let drops_nothing = Fall {
        item_drop: ItemDrop::Cancelled,
        ..default
    };
    let breaks = Fall {
        at_landing: AtLanding::Break,
        ..default
    };
    let log = default_of("minecraft:oak_log");
    let log_x = state("minecraft:oak_log", "axis", "x");
    let top_stairs = state("minecraft:oak_stairs", "half", "top");
    vec![
        sand("", default, 0),
        carries(
            r#"BlockState:"stone""#,
            "stone",
            default_of("minecraft:stone"),
        ),
        carries(
            r#"BlockState:{id:"oak_log",properties:{axis:"x"}}"#,
            "oak_log",
            log_x,
        ),
        carries(
            r#"BlockState:{id:"oak_log",properties:{axis:"x",nope:"1"}}"#,
            "oak_log",
            log_x,
        ),
        carries(
            r#"BlockState:{id:"oak_stairs",properties:{facing:"nope",half:"top"}}"#,
            "oak_stairs",
            top_stairs,
        ),
        carries(
            r#"BlockState:{id:"oak_log",Properties:{axis:"x"}}"#,
            "oak_log",
            log,
        ),
        sand(r#"BlockState:{Name:"minecraft:stone"}"#, default, 0),
        sand(r#"BlockState:"minecraft:oak_log[axis=x]""#, default, 0),
        sand(r#"BlockState:{id:"no_such_block"}"#, default, 0),
        sand("BlockState:1", default, 0),
        sand("Time:7", default, 7),
        sand("Time:7.9d", default, 7),
        sand("Time:-100", default, -100),
        sand(r#"Time:"7""#, default, 0),
        sand("DropItem:0b", drops_nothing, 0),
        sand("DropItem:1b", default, 0),
        sand("DropItem:[]", default, 0),
        sand("CancelDrop:1b", breaks, 0),
        sand("CancelDrop:256", default, 0),
    ]
}

fn each_key_of_a_falling_block_sets_its_value_or_the_default(
    server: &mut PlayServer,
    operator: Entity,
) {
    let rows = falling_block_rows(&crate::support::standalone_corpus().0);
    for (row, uuid) in rows.into_iter().zip(1000..) {
        let keys = row.keys;
        let line = format!("summon falling_block 8 100 8 {{UUID:[I;0,0,0,{uuid}],{keys}}}");
        let (reply, found) = reply_to_with(server, operator, &line, move |world| {
            let entity = (world.resource::<EntityIndex>()).get(EntityUuid::from_u128(uuid))?;
            let (falling, age) = world
                .entity(entity)
                .get_components::<(&Falling, &Age)>()
                .expect("the components of a falling block");
            Some((falling.fall, falling.age(*age)))
        });
        let TextContent::Translate {
            translate, with, ..
        } = &unwrapped(&reply).content
        else {
            panic!("a translated reply: {reply:?}");
        };
        assert_eq!(translate, "commands.summon.success", "{keys}");
        let [TranslateArg::Text(name)] = with.as_slice() else {
            panic!("one name: {reply:?}");
        };
        let block = Text::<Named>::translate(format!("block.minecraft.{}", row.block), vec![]);
        let expected = Text::translate("entity.minecraft.falling_block_type", vec![block]);
        assert_eq!(name.content, expected.content, "{keys}");

        let found = found.unwrap_or_else(|| panic!("no falling block for {keys}"));
        assert_eq!(found, (row.fall, row.age + TICKS_OF_A_COMMAND), "{keys}");
    }

    let oldest = "summon falling_block 8 100 8 {UUID:[I;0,0,0,999],Time:2147483647}";
    let (reply, found) = run_to(server, operator, oldest, |world| {
        world
            .resource::<EntityIndex>()
            .get(EntityUuid::from_u128(999))
    });
    assert_eq!(reply, "commands.summon.success");
    assert_eq!(
        found, None,
        "the maximum age ends the fall at the greatest age"
    );
}

fn each_kind_of_entity_reads_the_common_keys(server: &mut PlayServer, operator: Entity) {
    let after_two_ticks = 0.98_f64.powi(TICKS_OF_A_COMMAND);
    for ((kind, keys, speed), uuid) in [
        ("pig", "NoAI:1b,Motion:[1d,2d]", 0.0),
        ("pig", "NoAI:1b,Motion:[10d,0d,-11d]", 10.0),
        ("falling_block", "Motion:[1d,0d,-11d]", after_two_ticks),
        ("falling_block", "Motion:[1d,2d]", 0.0),
        (
            "item",
            r#"Item:{id:"stone",count:1},Motion:[1d,0d,-11d]"#,
            after_two_ticks,
        ),
    ]
    .into_iter()
    .zip(2000..)
    {
        let line = format!(
            r#"summon {kind} 8 100 8 {{UUID:[I;0,0,0,{uuid}],{keys},Rotation:[90f,10f],OnGround:0b,CustomName:"Bob",Tags:["a","b"]}}"#
        );
        let (reply, found) = reply_to_with(server, operator, &line, move |world| {
            let entity = (world.resource::<EntityIndex>()).get(EntityUuid::from_u128(uuid))?;
            let (placed, velocity, tags, custom_name) = world
                .entity(entity)
                .get_components::<(&Transform, &Velocity, &Tags, &CustomName)>()
                .expect("the components of the common keys");
            Some((
                placed.rotation,
                *velocity,
                tags.clone(),
                custom_name.clone(),
            ))
        });
        let TextContent::Translate {
            translate, with, ..
        } = &unwrapped(&reply).content
        else {
            panic!("a translated reply: {reply:?}");
        };
        assert_eq!(translate, "commands.summon.success", "{line}");
        let [TranslateArg::Text(name)] = with.as_slice() else {
            panic!("one name: {reply:?}");
        };
        let bob = Text::<Named>::plain("Bob");
        assert_eq!(name.content, bob.content, "{line}");

        let (rotation, velocity, tags, custom_name) =
            found.unwrap_or_else(|| panic!("no entity for {line}"));
        assert_eq!((rotation.yaw(), rotation.pitch()), (90.0, 10.0), "{line}");
        assert!((velocity.0.x - speed).abs() < 1e-6, "{velocity:?} {line}");
        assert_eq!(velocity.0.z, 0.0, "{line}");
        assert_eq!(tags, Tags(vec!["a".into(), "b".into()]), "{line}");
        assert_eq!(custom_name, CustomName(Some(bob)), "{line}");
    }
    run(server, operator, "kill @e[tag=a]");
}

fn trk_life_002_mixed_entities_of_one_tick_keep_the_command_order(
    server: &mut PlayServer,
    operator: Entity,
) {
    let stone = r#"Item:{id:"stone"},"#;
    let summoned: Vec<(u128, &str, &str)> = [
        ("item", stone),
        ("pig", ""),
        ("falling_block", ""),
        ("cow", ""),
        ("item", stone),
        ("falling_block", ""),
        ("pig", ""),
    ]
    .into_iter()
    .zip((0..7).rev())
    .map(|((kind, keys), uuid)| (3000 + uuid, kind, keys))
    .collect();
    for (uuid, kind, keys) in &summoned {
        let line = format!("summon {kind} 8 100 8 {{{keys}UUID:[I;0,0,0,{uuid}]}}");
        server.queue(
            operator,
            &ServerboundChatCommand {
                command: Bounded(&line),
            },
        );
    }
    let mut viewer = PacketViewer::new();
    let mut seen = Vec::new();
    let replicated = server
        .ticks(operator, 2)
        .into_iter()
        .filter(|payload| matches!(payload, PacketPayload::Replication(_)));
    viewer.receive(replicated, |packet| {
        if let ClientboundGamePacket::ClientboundAddEntity(add) = packet {
            seen.push((add.id.0, add.uuid.as_u128()));
        }
    });

    assert!(
        seen.is_sorted(),
        "ids in the order of the bundles: {seen:?}"
    );
    let seen: Vec<u128> = seen.into_iter().map(|(_, uuid)| uuid).collect();
    let summoned: Vec<u128> = summoned.into_iter().map(|(uuid, ..)| uuid).collect();
    assert_eq!(seen, summoned, "bundles in the order of the commands");
}

#[test]
fn trk_sum_005_each_key_sets_its_value_or_the_default() {
    let (mut server, operator) = start(Observing::Nothing);
    a_death_drops_what_the_loot_keys_select(&mut server, operator);
    each_key_of_a_falling_block_sets_its_value_or_the_default(&mut server, operator);

    each_kind_of_entity_reads_the_common_keys(&mut server, operator);
    trk_life_002_mixed_entities_of_one_tick_keep_the_command_order(&mut server, operator);

    for ((command, expected), uuid) in value_rows().into_iter().chain(rotation_rows()).zip(2..) {
        let line = command.replacen('{', &format!("{{UUID:[I;0,0,0,{uuid}],"), 1);
        assert_eq!(
            run(&mut server, operator, &line),
            "commands.summon.success",
            "{command}"
        );
        let (_, found) = server.ticks_to(operator, 1, move |world| values_of(world, uuid));
        let expected = expected.as_object().expect("the values").iter();
        for (key, value) in expected {
            if let Some(found) = found.get(key) {
                assert_eq!(found, value, "{key} of {command}");
            }
        }
    }

    for row in rows_of("summon_type") {
        if let Some(error) = row.get("error") {
            let command = command_of(&row);
            assert_eq!(run(&mut server, operator, command), *error, "{command}");
        }
    }

    for line in [
        "summon frog 8 -60 8 {AgeLocked:1b}",
        "summon pig 8 -60 8 {Color:1b}",
        "summon pig 8 -60 8 {Sheared:1b}",
        "summon pig 8 -60 8 {EggLayTime:5}",
        r#"summon sheep 8 -60 8 {variant:"cold"}"#,
        r#"summon sheep 8 -60 8 {sound_variant:"big"}"#,
        "summon zombified_piglin 8 -60 8 {AgeLocked:1b}",
        "summon pig 8 -60 8 {Glowing:1b}",
        "summon falling_block 8 100 8 {Glowing:1b}",
    ] {
        assert_eq!(
            run(&mut server, operator, line),
            "commands.summon.failed",
            "{line}"
        );
    }
}

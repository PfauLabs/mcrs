use mcrs_minecraft_registry_fixtures::sorted;
use std::path::Path;
use std::sync::LazyLock;

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::{Tag, TagRef};
use mcrs_minecraft_nbt_serde::{DEFAULT_INFLATE_LIMIT, from_gzip};
use mcrs_minecraft_save::{PlayerDat, read_player_dat, write_player_dat};
use uuid::Uuid;

static VANILLA: LazyLock<Vec<u8>> = LazyLock::new(|| fixture("vanilla_player").bytes());

fn temp_world(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mcrs_player_dat_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("players/data")).unwrap();
    dir
}

fn doubles(values: [f64; 3]) -> Tag {
    Tag::from(values.map(Tag::Double).to_vec())
}

#[test]
fn the_vanilla_file_reads_and_rewrites_with_every_key() {
    let world = temp_world("round_trip");
    let uuid = Uuid::from_u128(0x1234);
    std::fs::write(
        world
            .join("players/data")
            .join(format!("{}.dat", uuid.hyphenated())),
        VANILLA.as_slice(),
    )
    .unwrap();

    let dat = read_player_dat(&world, uuid)
        .unwrap()
        .expect("the file exists");
    assert_eq!(dat.data_version, VERSION.world_version);
    assert_eq!(dat.get("Pos"), Some(doubles([12.5, 64.0, -7.25]).view()));
    assert_eq!(
        dat.get("Rotation"),
        Some(Tag::from([90.0, -12.5].map(Tag::Float).to_vec()).view())
    );
    assert_eq!(
        dat.dimension().as_ref(),
        Some(&mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.to_buf())
    );
    assert_eq!(dat.get("SelectedItemSlot"), Some(TagRef::Int(3)));
    let inventory = dat
        .get("Inventory")
        .and_then(TagRef::as_list)
        .expect("the vanilla file has an inventory");
    let slots: Vec<i8> = inventory
        .iter()
        .filter_map(|entry| match entry.as_compound()?.get("Slot")? {
            TagRef::Byte(slot) => Some(slot),
            _ => None,
        })
        .collect();
    assert_eq!(slots, [0, 3, 9, 10, 20, 35]);
    let ids: Vec<_> = inventory
        .iter()
        .filter_map(|entry| entry.as_compound()?.get_str("id"))
        .collect();
    assert_eq!(ids[0], "minecraft:diamond_sword");
    assert_eq!(
        inventory
            .get_compound(2)
            .and_then(|entry| match entry.get("count")? {
                TagRef::Int(count) => Some(count),
                TagRef::Byte(count) => Some(count.into()),
                _ => None,
            }),
        Some(64)
    );
    let equipment = dat
        .get("equipment")
        .and_then(TagRef::as_compound)
        .expect("the vanilla file has equipment");
    let mut equipment_keys: Vec<_> = equipment.iter().map(|(key, _)| key.as_str()).collect();
    equipment_keys.sort_unstable();
    assert_eq!(equipment_keys, ["chest", "offhand"]);
    assert_eq!(
        equipment
            .get_compound("chest")
            .and_then(|entry| entry.get_str("id"))
            .as_deref(),
        Some("minecraft:leather_chestplate")
    );
    for key in [
        "EnderItems",
        "Fire",
        "Motion",
        "OnGround",
        "UUID",
        "XpLevel",
        "abilities",
        "foodLevel",
        "foodSaturationLevel",
    ] {
        assert!(dat.get(key).is_some(), "the key {key} is kept");
    }
    assert_eq!(dat.get("Fire"), Some(TagRef::Short(-20)));

    let other = Uuid::from_u128(0x5678);
    write_player_dat(&world, other, &dat).unwrap();
    let rewritten = std::fs::read(
        world
            .join("players/data")
            .join(format!("{}.dat", other.hyphenated())),
    )
    .unwrap();

    let read = |bytes: &[u8]| -> Compound {
        from_gzip(bytes, DEFAULT_INFLATE_LIMIT, &mut Budget::unlimited()).unwrap()
    };
    let original = read(&VANILLA);
    let ours = read(&rewritten);
    assert_eq!(
        sorted(Tag::Compound(original.clone())),
        sorted(Tag::Compound(ours.clone()))
    );

    let again = read_player_dat(&world, other).unwrap().unwrap();
    assert_eq!(again, dat);
    let _ = std::fs::remove_dir_all(world);
}

#[test]
fn a_missing_file_is_none_and_a_fresh_one_stamps_the_world_version() {
    let world = temp_world("fresh");
    let uuid = Uuid::from_u128(0x9);
    assert!(read_player_dat(&world, uuid).unwrap().is_none());
    write_player_dat(&world, uuid, &PlayerDat::default()).unwrap();
    let written = read_player_dat(&world, uuid).unwrap().unwrap();
    assert_eq!(written.data_version, VERSION.world_version);
    assert_eq!(written.get("Pos"), Some(doubles([0.0, 0.0, 0.0]).view()));
    assert!(written.get("Inventory").is_none());
    assert!(
        !Path::new(
            &world
                .join("players/data")
                .join(format!("{}.dat.tmp", uuid.hyphenated()))
        )
        .exists()
    );
    let _ = std::fs::remove_dir_all(world);
}

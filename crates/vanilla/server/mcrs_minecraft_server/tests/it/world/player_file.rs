use std::path::Path;

use bevy_ecs::world::World;
use mcrs_minecraft_engine_dimension::WorldSave;
use mcrs_minecraft_engine_player_flow::{UnreadablePlayerDat, save_player};
use mcrs_minecraft_engine_shared::{CaptureCause, GameProfile, PlayerFlying};
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_player_file_fixtures::load_player_file;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_save::{PlayerDat, read_player_dat, write_player_dat};

use crate::support::{slot_stack, stack};

const KEYS: [&str; 4] = ["Inventory", "EnderItems", "SelectedItemSlot", "equipment"];

fn vanilla_player() -> PlayerDat {
    let mut dat = PlayerDat::default();
    dat.root.insert(
        "Inventory",
        vec![
            slot_stack(0, "minecraft:diamond_sword", 1),
            slot_stack(8, "minecraft:torch", 64),
            slot_stack(20, "minecraft:cobblestone", 32),
        ],
    );
    dat.root.insert(
        "EnderItems",
        vec![
            slot_stack(0, "minecraft:ender_pearl", 16),
            slot_stack(26, "minecraft:emerald", 5),
        ],
    );
    dat.root.insert("SelectedItemSlot", 8);
    let mut equipment = Compound::new();
    equipment.insert("offhand", stack("minecraft:shield", 1));
    equipment.insert("chest", stack("minecraft:iron_chestplate", 1));
    equipment.insert("saddle", stack("minecraft:saddle", 1));
    dat.root.insert("equipment", equipment);
    dat
}

pub(crate) fn a_vanilla_player_file_writes_back_equal(world: &mut World, dir: &Path) {
    let id = Uuid::from_u128(0xabcd);
    let input = vanilla_player();
    write_player_dat(dir, id, &input).unwrap();

    world.insert_resource(WorldSave(dir.to_path_buf()));
    let player = world
        .spawn((
            GameProfile {
                id,
                username: "vanilla".to_owned(),
                properties: ProfileProperties::default(),
            },
            Transform::default(),
            PlayerGameMode::default(),
            PlayerFlying(false),
        ))
        .id();

    load_player_file(world, player, dir, id);
    assert!(
        world.get::<UnreadablePlayerDat>(player).is_none(),
        "the load rejected the file"
    );
    let dat = save_player(world, player, CaptureCause::Autosave).unwrap();
    write_player_dat(dir, id, &dat).unwrap();
    world.despawn(player);
    let output = read_player_dat(dir, id).unwrap().unwrap();

    for key in KEYS {
        assert_eq!(output.get(key), input.get(key), "{key} came back different");
    }
}

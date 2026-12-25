use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_column::Column;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session_fixtures::air_section;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_entity_visual_frame::SleepingBed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::{client_entity, drawing_app};

const BED: BlockPos = BlockPos::new(8, 0, 8);

#[test]
fn a_sleeping_player_takes_the_facing_of_its_bed() {
    let blocks = test_corpus().0.clone();
    let bed = blocks
        .block("minecraft:red_bed")
        .and_then(|entry| entry.with_text(entry.default_state_id, "facing", "east"))
        .expect("the corpus has a red bed that faces east");
    let mut store = ColumnStore::default();
    store.enter(ColumnLayout::new(-4, 8).expect("a column extent"));
    store.insert(
        ColumnPos::new(0, 0),
        Column::unlit(-4, vec![air_section(0); 8]),
    );
    store.set_block(BED, bed);
    let mut app = drawing_app();
    app.insert_resource(store)
        .insert_resource(blocks)
        .insert_resource(CurrentRegistries::new(test_registries().clone()));
    let player = app
        .world_mut()
        .spawn(client_entity(
            EntityType::Player,
            DVec3::new(8.5, 0.5625, 8.5),
        ))
        .id();
    app.world_mut().flush();
    let bed_of = |app: &App| app.world().get::<SleepingBed>(player).copied();
    assert_eq!(bed_of(&app), Some(SleepingBed(None)));

    app.world_mut()
        .get_mut::<SyncedData>(player)
        .expect("the player has synced data")
        .sleeping_position = Some(BED);
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);

    assert_eq!(bed_of(&app), Some(SleepingBed(Some(Direction::East))));
}

use std::borrow::Cow;

use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_column::Column;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_session_fixtures::air_section;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual_frame::{EntityLight, HostLight};
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_protocol_clientbound::chunk::{LightChunk, LightData};
use mcrs_minecraft_protocol_clientbound::light_codec::unpack_light_data;
use mcrs_voxel::ColumnPos;

use crate::{client_entity, drawing_app};

fn spawn_pig(app: &mut App, position: DVec3) -> Entity {
    app.world_mut()
        .spawn(client_entity(EntityType::Pig, position))
        .id()
}

fn teleport(app: &mut App, entity: Entity, position: DVec3) {
    app.world_mut()
        .get_mut::<PhysicsTransform>(entity)
        .expect("the pig has a transform")
        .translation = position;
}

fn frame(app: &mut App) {
    app.world_mut().run_schedule(PostUpdate);
}

fn unlit_store_at_origin() -> ColumnStore {
    let mut store = ColumnStore::default();
    store.insert(ColumnPos::new(0, 0), Column::unlit(0, vec![air_section(0)]));
    store
}

fn light_origin(store: &mut ColumnStore, lit: EntityLight) {
    let row = |level: u8| Cow::Owned(vec![LightChunk([level | level << 4; 2048])]);
    let light = LightData {
        sky_light_mask: Cow::Owned(vec![1 << 1]),
        block_light_mask: Cow::Owned(vec![1 << 1]),
        sky_light_arrays: row(lit.sky),
        block_light_arrays: row(lit.block),
        ..Default::default()
    };
    let update = unpack_light_data(light, 3).expect("unpack");
    store.relight(ColumnPos::new(0, 0), &update);
}

fn store_lit_at_origin(lit: EntityLight) -> ColumnStore {
    let mut store = unlit_store_at_origin();
    light_origin(&mut store, lit);
    store
}

#[test]
fn an_entity_that_snaps_into_a_lit_block_takes_its_light() {
    let lit = EntityLight { block: 5, sky: 3 };
    let mut app = drawing_app();
    app.insert_resource(store_lit_at_origin(lit));
    let pig = spawn_pig(&mut app, DVec3::new(200.5, 4.0, 8.5));
    frame(&mut app);
    assert_eq!(
        app.world().get::<EntityLight>(pig),
        Some(&EntityLight::OPEN_SKY),
        "no column holds the eye of the pig"
    );

    teleport(&mut app, pig, DVec3::new(8.5, 4.0, 8.5));
    frame(&mut app);

    assert_eq!(app.world().get::<EntityLight>(pig), Some(&lit));
}

#[test]
fn a_standing_entity_takes_the_light_that_arrives_for_its_column() {
    let lit = EntityLight { block: 5, sky: 3 };
    let mut app = drawing_app();
    let mut changes = Vec::new();
    let mut store = unlit_store_at_origin();
    store.drain_changes(&mut changes);
    app.insert_resource(store);
    let pig = spawn_pig(&mut app, DVec3::new(8.5, 4.0, 8.5));
    frame(&mut app);
    assert_eq!(
        app.world().get::<EntityLight>(pig),
        Some(&EntityLight { block: 0, sky: 0 }),
        "the column of the pig holds no light yet"
    );

    changes.clear();
    let mut store = app.world_mut().resource_mut::<ColumnStore>();
    light_origin(&mut store, lit);
    store.drain_changes(&mut changes);
    app.world_mut().write_message_batch(changes);
    frame(&mut app);

    assert_eq!(app.world().get::<EntityLight>(pig), Some(&lit));
}

#[test]
fn an_entity_with_host_light_keeps_the_light_of_its_host() {
    let host = EntityLight { block: 15, sky: 15 };
    let mut app = drawing_app();
    app.insert_resource(store_lit_at_origin(EntityLight { block: 5, sky: 3 }));
    let pig = spawn_pig(&mut app, DVec3::new(200.5, 4.0, 8.5));
    frame(&mut app);
    app.world_mut().entity_mut(pig).insert((HostLight, host));

    teleport(&mut app, pig, DVec3::new(8.5, 4.0, 8.5));
    frame(&mut app);

    assert_eq!(app.world().get::<EntityLight>(pig), Some(&host));
}

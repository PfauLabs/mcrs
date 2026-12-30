use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_entity_data::{
    DisplayText, Front, ShownBlock, TextAlignment, TextShadow,
};
use mcrs_minecraft_engine_entity_motion::still_entity;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::{ItemFrame, TextDisplay};
use mcrs_minecraft_entity_kind::{ClientMotion, TrackingRange, TracksVelocity, UpdateInterval};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::CustomName;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_registries::{CurrentRegistries, Named};
use mcrs_minecraft_registry_fixtures::{tag_members, test_item_table, test_registries};
use mcrs_minecraft_replication::{
    MobReport, MobSpawn, MobState, ReplicationData, ReportedEntry, SpawnLook,
};
use mcrs_minecraft_text::{IntoText, RawText};

use crate::motion::app;

fn tick(app: &mut App) -> Vec<EntityEvent<ReplicationData>> {
    let world = app.world_mut();
    world.run_schedule(FixedFirst);
    world.run_schedule(FixedUpdate);
    let deltas = world.resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .into_iter()
        .flat_map(|delta| delta.events)
        .map(|event| event.event)
        .collect()
}

fn entry(index: u8, value: MetaDataValue<'static>) -> ReportedEntry {
    ReportedEntry {
        entry: MetadataEntry { index, value },
        restart: false,
        at_default: false,
    }
}

fn wire(text: &Text<Named>) -> RawText<'static> {
    let mut scratch = Vec::new();
    write_text(text, &NoNames, &mut scratch)
        .expect("the text encodes")
        .into_owned()
}

fn entries(entries: Vec<ReportedEntry>) -> Vec<EntityEvent<ReplicationData>> {
    vec![EntityEvent::Data(MobReport::Entries(entries).into())]
}

#[test]
fn a_text_display_of_components_spawns_and_reports_each_change_once() {
    let mut app = app(|blocks| blocks.stone);
    let uuid = EntityUuid::from_u128(7);
    let position = DVec3::new(0.5, 3.0, 0.5);
    let hologram = app
        .world_mut()
        .spawn((
            TextDisplay,
            still_entity(uuid, position, OrientationState::facing(90.0, 15.0)),
            DisplayText("Lobby".into_text()),
            TextShadow(true),
            TextAlignment::Left,
            TrackingRange(4),
        ))
        .id();
    assert_eq!(
        tick(&mut app),
        [EntityEvent::Spawn(
            MobReport::Spawn(MobSpawn {
                entity_type: EntityType::TextDisplay,
                tracking_range: TrackingRange(4),
                update_interval: UpdateInterval::ticks(1),
                tracks_velocity: TracksVelocity(true),
                client_motion: ClientMotion::of(EntityType::TextDisplay),
                living: false,
                uuid: uuid.0,
                state: MobState {
                    position,
                    yaw: 90.0,
                    pitch: 15.0,
                    head_yaw: 90.0,
                    ..MobState::default()
                },
                look: SpawnLook::Custom { data: 0 },
                entries: vec![
                    entry(23, MetaDataValue::Text(wire(&"Lobby".into_text()))),
                    entry(27, MetaDataValue::Byte(0x09)),
                ],
            })
            .into()
        )]
    );
    assert_eq!(tick(&mut app), []);

    app.world_mut()
        .entity_mut(hologram)
        .insert(DisplayText("Arena".into_text()));
    assert_eq!(
        tick(&mut app),
        entries(vec![entry(
            23,
            MetaDataValue::Text(wire(&"Arena".into_text()))
        )])
    );

    app.world_mut().entity_mut(hologram).remove::<TextShadow>();
    assert_eq!(
        tick(&mut app),
        entries(vec![entry(27, MetaDataValue::Byte(0x08))])
    );

    app.world_mut()
        .entity_mut(hologram)
        .insert(ShownBlock::default());
    assert_eq!(tick(&mut app), []);

    app.world_mut().despawn(hologram);
    assert_eq!(tick(&mut app), [EntityEvent::Despawn]);
}

#[test]
fn an_item_frame_spawns_with_its_front_as_the_spawn_data() {
    let mut app = app(|blocks| blocks.stone);
    let uuid = EntityUuid::from_u128(8);
    let position = DVec3::new(0.0, 3.0, 0.0);
    app.world_mut().spawn((
        ItemFrame,
        still_entity(uuid, position, OrientationState::default()),
        Front(Direction::East),
    ));
    assert_eq!(
        tick(&mut app),
        [EntityEvent::Spawn(
            MobReport::Spawn(MobSpawn {
                entity_type: EntityType::ItemFrame,
                tracking_range: TrackingRange(10),
                update_interval: UpdateInterval::Never,
                tracks_velocity: TracksVelocity(false),
                client_motion: ClientMotion::of(EntityType::ItemFrame),
                living: false,
                uuid: uuid.0,
                state: MobState {
                    position,
                    ..MobState::default()
                },
                look: SpawnLook::Custom { data: 5 },
                entries: vec![entry(8, MetaDataValue::Direction(Direction::East))],
            })
            .into()
        )]
    );
}

fn named_stick(blocks: &str) -> Text<Named> {
    let snbt = format!(
        r#"{{text:"x",italic:false,hover_event:{{action:"show_item",id:"minecraft:stick",components:{{"minecraft:can_break":{{blocks:{blocks}}}}}}}}}"#
    );
    let tag = mcrs_minecraft_snbt::parse_compound(&snbt).expect("the text is SNBT");
    from_tag(NbtTag::Compound(tag)).expect("the text reads")
}

#[test]
fn a_custom_name_reaches_a_client_without_the_tag_as_the_members() {
    let mut app = app(|blocks| blocks.stone);
    let items = test_item_table();
    app.insert_resource(SetForm::Members)
        .insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(items);
    let members = tag_members::<Block>(test_registries(), "minecraft:sand").join("\",\"");
    let tagged = named_stick("\"#minecraft:sand\"");
    let listed = entry(
        2,
        MetaDataValue::OptionalText(Some(wire(&named_stick(&format!("[\"{members}\"]"))))),
    );
    let frame = app
        .world_mut()
        .spawn((
            ItemFrame,
            still_entity(
                EntityUuid::from_u128(9),
                DVec3::new(0.0, 3.0, 0.0),
                OrientationState::default(),
            ),
            CustomName(Some(tagged.clone())),
        ))
        .id();
    let spawned: Vec<_> = tick(&mut app)
        .into_iter()
        .filter_map(|event| match event {
            EntityEvent::Spawn(ReplicationData::Mob(MobReport::Spawn(spawn))) => {
                Some(spawn.entries)
            }
            _ => None,
        })
        .collect();
    assert_eq!(spawned, [vec![listed.clone()]]);

    app.world_mut()
        .entity_mut(frame)
        .insert(CustomName(Some(tagged)));
    assert_eq!(tick(&mut app), entries(vec![listed]));
}

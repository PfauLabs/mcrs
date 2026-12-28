use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{on_message, run_once};
use bevy_ecs::system::{Commands, Local, Query, Res};
use bytes::Bytes;
use glam::{DVec3, Vec3};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::LightLevel;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, EntityBirths};
use mcrs_minecraft_engine_entity_data::{
    Billboard, Brightness, CustomName, DisplayScale, DisplayText, EntityDataAppExt, EntryData,
    EntryValue, Front, InteractionHeight, InteractionWidth, InterpolationDuration,
    InterpolationStart, ItemDisplayContext, ItemRotation, NameVisible, NoBasePlate, RightArmPose,
    ShowArms, ShownBlock, ShownItem, TextShadow, Translation,
};
use mcrs_minecraft_engine_entity_motion::still_entity;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::PlayerEnteredWorld;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_entity_kind::kind::{
    ArmorStand, BlockDisplay, Interaction, ItemDisplay, ItemFrame, Pig, TextDisplay,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundAddEntity;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::{ByteAngle, LpVec3, entity_data_index};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::{IntoText, NamedColor};
use mcrs_voxel::ColumnPos;

const SECOND: u32 = 20;
const TEXT_LIFETIME_SECONDS: u32 = 60;
// The engine counts its own ids up from zero.
const GREETER: i32 = 2_000_000_000;

/// Spawns one still entity of each kind in front of `origin`, in each dimension world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HologramPlugin {
    pub(crate) origin: DVec3,
}

impl Plugin for HologramPlugin {
    fn build(&self, app: &mut App) {
        // An `Entity` is valid only in its dimension world, so all the systems run there.
        app.add_dimension_plugin(DimensionHologramPlugin {
            origin: self.origin,
        });
    }
}

#[derive(Clone, Copy)]
struct DimensionHologramPlugin {
    origin: DVec3,
}

impl Plugin for DimensionHologramPlugin {
    fn build(&self, app: &mut App) {
        // A row of the plugin's own: the library has no component for this entry.
        app.entity_data(EntityType::ALL)
            .entry::<FrozenTicks>(entity_data_index::TICKS_FROZEN);
        app.insert_resource(Origin(self.origin))
            .add_observer(report_removal)
            .add_systems(
                FixedUpdate,
                (
                    spawn_holograms.run_if(run_once),
                    greet.run_if(on_message::<PlayerEnteredWorld>),
                    (age, count_seconds, pulse_block)
                        .chain()
                        .run_if(a_second_passed),
                )
                    .in_set(TickSet::Simulate),
            );
    }
}

/// Marks the entities that the plugin owns.
#[derive(Component)]
struct Hologram;

/// The age of a hologram in seconds.
#[derive(Component, Default)]
struct Age(u32);

#[derive(Component, Default)]
#[component(immutable)]
struct FrozenTicks(i32);

impl EntryValue for FrozenTicks {
    fn entry(&self) -> EntryData {
        EntryData::Value(MetaDataValue::VarInt(VarInt(self.0)))
    }
}

#[derive(Resource)]
struct Origin(DVec3);

fn spawn_holograms(
    mut commands: Commands,
    origin: Res<Origin>,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
    items: Res<ItemTable>,
) {
    let mut hasher = DefaultHasher::new();
    "mcrs_minecraft_hologram".hash(&mut hasher);
    let source = BirthSource::Plugin(hasher.finish());
    let mut uuid =
        || -> EntityUuid { births.born(&source, sequences.next(births.tick(), &source)) };
    // `x` grows to the left of the player and `z` away from the player.
    let place = |x, y, z| origin.0 + DVec3::new(x, y, z);
    let facing_player = OrientationState::facing(180.0, 0.0);

    commands.spawn((
        Hologram,
        TextDisplay,
        still_entity(uuid(), place(0.0, 2.5, 5.0), facing_player),
        Age::default(),
        DisplayText("Hologram".into_text()),
        Billboard::Center,
        TextShadow(true),
        Brightness::Fixed {
            block: LightLevel::MAX,
            sky: LightLevel::MAX,
        },
    ));

    let grass = blocks.default_state_of(Block::GrassBlock.id());
    commands.spawn((
        Hologram,
        BlockDisplay,
        still_entity(uuid(), place(-1.5, 1.0, 5.0), OrientationState::default()),
        Age::default(),
        ShownBlock(grass),
        DisplayScale(Vec3::splat(0.5)),
        centred(0.5),
        InterpolationDuration(SECOND.cast_signed()),
    ));

    let names = RegistryNames::new(&registries, &items);
    let diamond = ItemTemplate::new(Kind(Item::Diamond.id().number()), Count::ONE);
    let diamond = match WireStack::write(Some(&diamond), &names) {
        Ok(stack) => stack,
        Err(error) => {
            bevy_log::error!("the diamond has no wire form: {error:?}");
            return;
        }
    };
    commands.spawn((
        Hologram,
        ItemDisplay,
        still_entity(uuid(), place(1.5, 1.0, 5.0), OrientationState::default()),
        ShownItem(diamond.clone()),
        ItemDisplayContext::Ground,
    ));

    // The position of an item frame is its block cell. The front `Up` puts it on the floor.
    commands.spawn((
        Hologram,
        ItemFrame,
        still_entity(
            uuid(),
            place(0.0, 0.0, 3.0).floor(),
            OrientationState::default(),
        ),
        Front(Direction::Up),
        ShownItem(diamond),
        ItemRotation::new(1).unwrap_or_default(),
    ));

    commands.spawn((
        Hologram,
        ArmorStand,
        still_entity(uuid(), place(3.0, 0.0, 5.0), facing_player),
        ShowArms(true),
        NoBasePlate(true),
        RightArmPose(Vec3::new(-110.0, 0.0, 0.0)),
        CustomName(Some("Guide".into_text().color(NamedColor::Gold))),
        NameVisible(true),
    ));

    // A pig without the components of a mob does not think or move. It only shakes with cold.
    commands.spawn((
        Hologram,
        Pig,
        still_entity(uuid(), place(-3.0, 0.0, 5.0), facing_player),
        CustomName(Some("Statue".into_text())),
        NameVisible(true),
        FrozenTicks(140),
    ));

    commands.spawn((
        Hologram,
        Interaction,
        still_entity(uuid(), place(0.0, 0.0, 5.0), OrientationState::default()),
        InteractionWidth(1.0),
        InteractionHeight(2.5),
    ));

    bevy_log::info!("the holograms are spawned");
}

/// Shows an armor stand that no other player sees. It is not an entity of the world.
fn greet(
    mut entered: MessageReader<PlayerEnteredWorld>,
    players: Query<&Owner>,
    origin: Res<Origin>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let position = origin.0 + DVec3::new(-4.5, 0.0, 5.0);
    let mut packet = Vec::new();
    let shown = ClientboundAddEntity {
        id: VarInt(GREETER),
        uuid: Uuid::from_u128(GREETER as u128),
        kind: EntityType::ArmorStand,
        pos: position,
        movement: LpVec3::default(),
        pitch: ByteAngle(0),
        yaw: ByteAngle::from_degrees(180.0),
        head_yaw: ByteAngle::from_degrees(180.0),
        data: VarInt(0),
    };
    if let Err(error) = shown.encode_with_id(&mut packet) {
        bevy_log::error!("the greeter has no wire form: {error}");
        return;
    }
    let packet = Bytes::from(packet);
    let column = ColumnPos::from(position);
    for &PlayerEnteredWorld { player } in entered.read() {
        if let Ok(&Owner(session)) = players.get(player) {
            // As scenery, the packet waits for its column and does not delay the ground.
            let packet = packet.clone();
            packets.write(to(session, PacketPayload::Scenery { column, packet }));
        }
    }
}

// A block display grows from its corner, so the translation keeps the block on its position.
fn centred(scale: f32) -> Translation {
    Translation(Vec3::new(-scale / 2.0, 0.0, -scale / 2.0))
}

// The attribute tells the linter of this repository that the condition fires on an event.
#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn a_second_passed(mut ticks: Local<u32>) -> bool {
    *ticks = (*ticks + 1) % SECOND;
    *ticks == 0
}

fn age(mut ages: Query<&mut Age>) {
    for mut age in &mut ages {
        age.0 = age.0.wrapping_add(1);
    }
}

fn count_seconds(mut commands: Commands, texts: Query<(Entity, &Age), With<TextDisplay>>) {
    for (entity, age) in &texts {
        if age.0 >= TEXT_LIFETIME_SECONDS {
            commands.entity(entity).despawn();
        } else {
            // An `insert` is the whole update: the viewers get the new entry in this tick.
            let text = format!("Hologram: {} s", age.0);
            commands
                .entity(entity)
                .insert(DisplayText(text.into_text()));
        }
    }
}

fn pulse_block(mut commands: Commands, blocks: Query<(Entity, &Age), With<BlockDisplay>>) {
    for (entity, age) in &blocks {
        let scale = if age.0 % 2 == 0 { 0.5 } else { 1.5 };
        // Each insert of `InterpolationStart` starts a transition, also with an equal value.
        commands.entity(entity).insert((
            DisplayScale(Vec3::splat(scale)),
            centred(scale),
            InterpolationStart(0),
        ));
    }
}

// The observer also hears `kill` and each despawn of another plugin.
fn report_removal(removed: On<Remove<Hologram>>, texts: Query<&Age, With<TextDisplay>>) {
    let expired = texts
        .get(removed.entity)
        .is_ok_and(|age| age.0 >= TEXT_LIFETIME_SECONDS);
    if !expired {
        bevy_log::info!("somebody else removed the hologram {}", removed.entity);
    }
}

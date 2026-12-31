use std::path::Path;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::time::Duration;

use bevy::platform::cell::SyncCell;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::ClientSession;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_connection::PlayWriter;
use mcrs_minecraft_client_local_world::{LocalServerError, LocalWorldOrigin, OpenLocalWorld};
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_login::login::{LoginSettings, ServicesKeysSource};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetContent;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundContainerSetSlot;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetCursorItem;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetPlayerInventory;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCreativeModeSlot;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerAnswers {
    pub slots: u32,
    pub cursors: u32,
    pub contents: u32,
    pub player_slots: u32,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatFeedback(pub u32);

pub fn count_server_answers(app: &mut App) {
    app.init_resource::<ServerAnswers>()
        .init_resource::<ChatFeedback>()
        .add_observer(
            |_: On<Received<ClientboundContainerSetSlot>>, mut answers: ResMut<ServerAnswers>| {
                answers.slots += 1;
            },
        )
        .add_observer(
            |_: On<Received<ClientboundSetCursorItem>>, mut answers: ResMut<ServerAnswers>| {
                answers.cursors += 1;
            },
        )
        .add_observer(
            |_: On<Received<ClientboundContainerSetContent>>,
             mut answers: ResMut<ServerAnswers>| {
                answers.contents += 1;
            },
        )
        .add_observer(
            |_: On<Received<ClientboundSetPlayerInventory>>, mut answers: ResMut<ServerAnswers>| {
                answers.player_slots += 1;
            },
        )
        .add_observer(
            |_: On<Received<ClientboundSystemChatPacket<'static>>>,
             mut feedback: ResMut<ChatFeedback>| {
                feedback.0 += 1;
            },
        );
}

#[derive(Resource)]
pub struct CreativeSlotTap(Sender<Option<ReceivedCreativeSlot>>);

#[derive(Resource)]
struct CreativeSlotReceiver(SyncCell<Receiver<Option<ReceivedCreativeSlot>>>);

#[derive(Clone, Debug)]
pub struct ReceivedCreativeSlot {
    pub slot: i16,
    pub stack: Option<ItemStack>,
}

pub fn record_creative_slots(app: &mut App) {
    let (sender, receiver) = mpsc::channel();
    app.insert_resource(CreativeSlotTap(sender))
        .insert_resource(CreativeSlotReceiver(SyncCell::new(receiver)));
}

pub fn received_creative_slots(world: &mut World) -> Option<Vec<ReceivedCreativeSlot>> {
    world
        .resource_mut::<CreativeSlotReceiver>()
        .0
        .get()
        .try_iter()
        .collect()
}

pub fn offline_server(server: &mut App) {
    server.insert_resource(LoginMode::Offline);
}

pub fn online_server_without_services(server: &mut App) {
    server.insert_resource(LoginSettings {
        services_keys: ServicesKeysSource::Off,
        ..LoginSettings::default()
    });
}

pub(crate) fn tap_server(
    build: impl FnOnce() -> Result<App, LocalServerError> + Send + 'static,
    tap: Option<&CreativeSlotTap>,
) -> impl FnOnce() -> Result<App, LocalServerError> + Send + 'static {
    let sender = tap.map(|tap| tap.0.clone());
    move || {
        let mut app = build()?;
        if let Some(sender) = sender {
            app.add_observer(
                move |received: On<Received<ServerboundSetCreativeModeSlot<'static>>>,
                      registries: Res<CurrentRegistries>,
                      table: Res<ItemTable>| {
                    if let Some(packet) = received.packet() {
                        let names = RegistryNames::new(&registries, &table);
                        let stack = packet.item.read(&names, &mut Budget::unlimited()).ok();
                        let read = stack.map(|stack| ReceivedCreativeSlot {
                            slot: packet.slot,
                            stack: stack.map(|stack| ItemStack::normalize(stack, &names)),
                        });
                        sender.send(read).ok();
                    }
                },
            );
        }
        Ok(app)
    }
}

pub fn open(app: &mut App, folder: &Path) {
    app.world_mut().write_message(OpenLocalWorld {
        folder: folder.to_owned(),
        host: None,
        origin: LocalWorldOrigin::Opened,
        lock: None,
    });
}

pub fn update_until(app: &mut App, mut done: impl FnMut(&mut App) -> bool) {
    while !done(app) {
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
}

pub fn joined(app: &mut App) -> bool {
    app.world_mut()
        .query_filtered::<(), (With<ClientSession>, With<JoinedGame>)>()
        .iter(app.world())
        .next()
        .is_some()
}

pub fn creative_player(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &PlayerGameMode), (With<PlayerHolders>, With<Slots>)>()
        .iter(world)
        .find(|(_, game_mode)| game_mode.0 == GameMode::Creative)
        .map(|(player, _)| player)
}

pub fn round_trip(app: &mut App) -> Option<()> {
    for _ in 0..2 {
        let seen = app.world().resource::<ChatFeedback>().0;
        connection(app.world_mut())?.write_packet(&ServerboundChatCommand {
            command: Bounded("time query gametime"),
        });
        update_until(app, |app| app.world().resource::<ChatFeedback>().0 > seen);
    }
    Some(())
}

pub fn connection(world: &mut World) -> Option<PlayWriter<'_>> {
    world
        .query_filtered::<PlayConnection, With<JoinedGame>>()
        .single_mut(world)
        .ok()?
        .writer()
}

#[must_use]
pub fn player_slot(entry: u16) -> Option<u16> {
    match entry {
        9..=35 => Some(entry),
        36..=44 => Some(entry - 36),
        45 => Some(40),
        _ => None,
    }
}

#[must_use]
pub fn item_kind(world: &World, name: &str) -> Option<Kind> {
    let location = ResourceLocation::read(name).ok()?;
    world.resource::<ItemTable>().id(location).map(Kind)
}

pub fn give(world: &mut World, viewer: Entity, entry: u16, value: Option<ItemStack>) -> Option<()> {
    let names = RegistryNames::new(
        world.resource::<CurrentRegistries>(),
        world.resource::<ItemTable>(),
    );
    let mut scratch = Vec::new();
    let item = WireStackWithLength::write(
        value.as_ref().map(ItemStack::as_template),
        &names,
        &mut scratch,
    )
    .ok()?;
    connection(world)?.write_packet(&ServerboundSetCreativeModeSlot {
        slot: i16::try_from(entry).ok()?,
        item,
    });
    put_local(world, viewer, entry, value)
}

pub fn put_local(
    world: &mut World,
    viewer: Entity,
    entry: u16,
    value: Option<ItemStack>,
) -> Option<()> {
    let index = player_slot(entry)?;
    let occupant = world
        .get::<Slots>(viewer)
        .and_then(|slots| slots.get(usize::from(index)));
    let mut commands = world.commands();
    if let Some(occupant) = occupant {
        commands.entity(occupant).despawn();
    }
    if let Some(value) = value {
        commands.spawn_stack(value).put_at(viewer, index);
    }
    world.flush();
    Some(())
}

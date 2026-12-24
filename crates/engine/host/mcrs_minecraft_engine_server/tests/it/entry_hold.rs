use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query};
use mcrs_minecraft_engine_connection::HoldsEntry;
use mcrs_minecraft_engine_connection::server_side_connection_event::{Auth, OfferResourcePacks};
use mcrs_minecraft_engine_login::{ConfigurationStep, ResourcePackCommandsExt};
use mcrs_minecraft_protocol::common::{ResourcePackPush, ResourcePackStatus};
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;

use crate::configuration_client::{Client, Configured, TIMEOUT, app, with_client};

const PACK: Uuid = Uuid::from_u128(1);

fn pack() -> ResourcePackPush {
    ResourcePackPush {
        id: PACK,
        url: "https://example.com/pack.zip".to_owned(),
        hash: String::new().into(),
        required: true,
        prompt: None,
    }
}

#[derive(Component)]
struct ProfileLoad;

struct ProfilePlugin {
    loaded: Arc<AtomicBool>,
}

impl Plugin for ProfilePlugin {
    fn build(&self, app: &mut App) {
        let loaded = self.loaded.clone();
        app.add_observer(|auth: On<Auth>, mut commands: Commands| {
            commands.spawn((ProfileLoad, HoldsEntry(auth.entity)));
        });
        app.add_systems(
            Update,
            move |loads: Query<Entity, With<ProfileLoad>>, mut commands: Commands| {
                if loaded.load(Ordering::Relaxed) {
                    for load in &loads {
                        commands.entity(load).despawn();
                    }
                }
            },
        );
    }
}

#[derive(Component)]
struct AddressLookup;

struct PackPlugin {
    found: Arc<AtomicBool>,
}

impl Plugin for PackPlugin {
    fn build(&self, app: &mut App) {
        let found = self.found.clone();
        app.add_observer(|offer: On<OfferResourcePacks>, mut commands: Commands| {
            commands.spawn((AddressLookup, HoldsEntry(offer.entity)));
        });
        app.add_systems(
            Update,
            move |lookups: Query<(Entity, &HoldsEntry), With<AddressLookup>>,
                  mut commands: Commands| {
                if found.load(Ordering::Relaxed) {
                    for (lookup, &HoldsEntry(connection)) in &lookups {
                        commands.entity(lookup).despawn();
                        commands.entity(connection).offer_resource_pack(pack());
                    }
                }
            },
        );
    }
}

#[test]
fn login_join_010_the_holds_of_two_plugins_end_apart() {
    let loaded = Arc::new(AtomicBool::new(false));
    let found = Arc::new(AtomicBool::new(false));
    let mut app = app();
    app.add_plugins((
        ProfilePlugin {
            loaded: loaded.clone(),
        },
        PackPlugin {
            found: found.clone(),
        },
    ));

    with_client(app, async |address| {
        let mut client = Client::join(address, "two").await;
        assert!(client.is_quiet().await, "two holds keep the connection");
        found.store(true, Ordering::Relaxed);
        assert_eq!(client.configured().await, Configured::Push(pack()));
        client
            .answer(PACK, ResourcePackStatus::SuccessfullyLoaded)
            .await;
        assert!(
            client.is_quiet().await,
            "the end of one hold does not end the other"
        );
        loaded.store(true, Ordering::Relaxed);
        assert_eq!(client.configured().await, Configured::Finished);
    });
}

#[test]
fn login_join_010_a_hold_counts_until_the_configuration_finishes() {
    let release = Arc::new(AtomicBool::new(false));
    let released = release.clone();
    let mut app = app();
    app.add_systems(
        Update,
        |steps: Query<(Entity, &ConfigurationStep)>,
         mut held: Local<Option<ConfigurationStep>>,
         mut commands: Commands| {
            for (connection, step) in &steps {
                if matches!(
                    step,
                    ConfigurationStep::Preparing | ConfigurationStep::Finishing
                ) && held.as_ref() != Some(step)
                {
                    *held = Some(step.clone());
                    commands.spawn(HoldsEntry(connection));
                }
            }
        },
    );
    app.add_systems(
        Update,
        move |holds: Query<Entity, With<HoldsEntry>>, mut commands: Commands| {
            if released.swap(false, Ordering::Relaxed) {
                commands.entity(holds.single().unwrap()).despawn();
            }
        },
    );

    with_client(app, async |address| {
        let mut client = Client::join(address, "late").await;
        assert!(
            client.is_quiet().await,
            "a hold in the spawn preparation keeps the connection"
        );
        release.store(true, Ordering::Relaxed);
        assert_eq!(client.configured().await, Configured::Finished);
        client
            .io
            .send_packet(&ServerboundFinishConfiguration)
            .await
            .unwrap();
        client.game_packet::<ClientboundLogin>().await;
    });
}

#[test]
fn login_join_010_a_closed_connection_ends_its_holds() {
    let mut app = app();
    app.add_plugins(ProfilePlugin {
        loaded: Arc::new(AtomicBool::new(false)),
    });
    let (sender, ended) = channel();
    app.add_observer(move |_: On<Remove<ProfileLoad>>| sender.send(()).unwrap());

    with_client(app, async |address| {
        let mut client = Client::join(address, "leaves").await;
        assert!(client.is_quiet().await, "the hold keeps the connection");
        drop(client);
        assert_eq!(ended.recv_timeout(TIMEOUT), Ok(()));
    });
}

use bevy::app::{TaskPoolOptions, TaskPoolPlugin};
use bevy::asset::io::AssetSourceId;
use bevy::prelude::*;
use bytes::Bytes;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_connection::RegistriesReceived;
use mcrs_minecraft_client_session::{ClientRegistriesPlugin, LastConfiguration, asset_source};
use mcrs_minecraft_client_session_fixtures::receive;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::DimensionAttributes;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_inventory_predict::InventoryPredictPlugin;
use mcrs_minecraft_network::join::Configuration;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::configuration::Entry;
use mcrs_minecraft_protocol::configuration::{
    ClientboundRegistryData, ClientboundUpdateTags, RegistryTags, TagGroup,
};
use mcrs_minecraft_protocol::{Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound;
use mcrs_minecraft_registries::{ClientPacks, CurrentRegistries, Registries};
use mcrs_minecraft_registry_fixtures::{sent_by, test_packs, test_registries};
use mcrs_minecraft_registry_receive::Received;
use mcrs_minecraft_resource::{
    EnabledFeatures, RegistryValue, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf, rl,
};
use mcrs_minecraft_resource_id::Id;
use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::session::set_connection_state;

pub fn boot(extra: impl FnOnce(&mut App)) -> App {
    let assets = std::fs::canonicalize("../../..")
        .unwrap()
        .join("assets")
        .display()
        .to_string();

    let mut app = App::new();
    app.add_plugins(TaskPoolPlugin {
        task_pool_options: TaskPoolOptions::with_num_threads(2),
    })
    .register_asset_source(
        AssetSourceId::Default,
        asset_source(&mcrs_minecraft_assets::packs::PackRoots {
            assets: assets.clone(),
            vanilla: mcrs_minecraft_client_jar::installed_vanilla()
                .expect("the vanilla data pack is installed")
                .clone(),
        }),
    );
    app.add_plugins(AssetPlugin {
        file_path: assets,
        watch_for_changes_override: Some(false),
        ..default()
    })
    .add_plugins((
        ClientRegistriesPlugin {
            local_corpus: Some(test_packs()),
            ..default()
        },
        InventoryPredictPlugin,
    ));
    extra(&mut app);
    app.finish();
    app.cleanup();
    app
}

pub fn receive_registries(app: &mut App, connection: Entity, edit: impl FnOnce(&mut Received)) {
    let mut registries = sent_by(test_registries(), ClientPacks::Known);
    edit(&mut registries);
    receive_configuration(app, connection, configuration_of(&registries));
}

fn receive_configuration(app: &mut App, connection: Entity, configuration: Configuration) {
    app.world_mut().trigger(RegistriesReceived {
        entity: connection,
        configuration,
    });
    app.world_mut().flush();
}

fn update_tags(received: &Received) -> ClientboundUpdateTags<'_> {
    ClientboundUpdateTags {
        registries: received
            .tags
            .iter()
            .map(|(registry, tags)| RegistryTags {
                registry: registry.as_location(),
                tags: tags
                    .iter()
                    .map(|(name, members)| TagGroup {
                        name: name.as_location(),
                        entries: members.iter().copied().map(VarInt).collect(),
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn configuration_of(received: &Received) -> Configuration {
    let registry_data = received
        .registries
        .iter()
        .map(|(registry, entries)| {
            body(&ClientboundRegistryData {
                registry: registry.as_location(),
                entries: entries
                    .iter()
                    .map(|(id, data)| Entry {
                        id: id.as_location(),
                        data: data.as_ref().map(Cow::Borrowed),
                    })
                    .collect(),
            })
        })
        .collect();
    Configuration {
        registry_data,
        tags: vec![body(&update_tags(received))],
        enabled_features: None,
        vanilla_known: true,
    }
}

fn body<P: Encode>(packet: &P) -> Bytes {
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();
    body.into()
}

pub fn received_id<V: RegistryValue + 'static>(app: &App, name: &str) -> Id<V::Registry> {
    let registry = app
        .world()
        .resource::<CurrentRegistries>()
        .registry::<V>()
        .expect("the registry is received");
    registry
        .by_name(&ResourceLocationBuf::read(name).unwrap())
        .unwrap_or_else(|| panic!("{name} is not received"))
}

type Contents = BTreeMap<String, (Vec<String>, Vec<(String, Vec<u16>)>)>;

fn contents(set: &Registries, registries: &[String]) -> Contents {
    registries
        .iter()
        .map(|registry| {
            let key = ResourceLocationBuf::read(registry).unwrap();
            let names = set
                .names_of(&key)
                .map(|names| names.iter().map(ToString::to_string).collect())
                .unwrap_or_default();
            let tags = set
                .tags_of(key.as_location())
                .map(|tags| {
                    tags.map(|(name, members)| (name.to_string(), members.to_vec()))
                        .collect()
                })
                .unwrap_or_default();
            (registry.clone(), (names, tags))
        })
        .collect()
}

#[test]
fn registry_data_that_does_not_decode_drops_the_connection() {
    let mut app = boot(|_| {});
    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    receive_configuration(
        &mut app,
        connection,
        Configuration {
            registry_data: vec![Bytes::from_static(&[0xff])],
            ..Configuration::default()
        },
    );

    assert!(app.world().get_entity(connection).is_err());
    assert!(app.world().get_resource::<CurrentRegistries>().is_none());
}

fn remove_pickaxe_tag(received: &mut Received) {
    let (_, tags) = received
        .tags
        .iter_mut()
        .find(|(registry, _)| *registry == "minecraft:block")
        .unwrap();
    tags.retain(|(name, _)| *name != "minecraft:mineable/pickaxe");
}

#[test]
fn a_configuration_without_a_tag_that_an_item_names_drops_the_connection() {
    let mut app = boot(|_| {});
    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    receive_registries(&mut app, connection, remove_pickaxe_tag);

    assert!(
        app.world().get_entity(connection).is_err(),
        "the connection ends when an item names a block tag that the server left out"
    );
    assert!(
        app.world().get_resource::<CurrentRegistries>().is_none(),
        "a refused configuration installs no registries"
    );
}

#[test]
fn a_play_update_without_a_tag_that_an_item_names_empties_the_tag() {
    let mut app = boot(|_| {});
    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    receive_registries(&mut app, connection, |_| {});
    let block = ["minecraft:block".to_owned()];
    let mut expected = contents(app.world().resource::<CurrentRegistries>(), &block);
    let (_, tags) = expected.get_mut("minecraft:block").unwrap();
    let (_, members) = tags
        .iter_mut()
        .find(|(name, _)| name == "minecraft:mineable/pickaxe")
        .unwrap();
    members.clear();

    let mut update = sent_by(test_registries(), ClientPacks::Known);
    remove_pickaxe_tag(&mut update);
    let packet = clientbound::ClientboundUpdateTags {
        registries: update_tags(&update).registries,
    };
    receive(&mut app, connection, &packet).unwrap();

    let mut actual = contents(app.world().resource::<CurrentRegistries>(), &block);
    for tags in [&mut expected, &mut actual] {
        tags.get_mut("minecraft:block").unwrap().1.sort();
    }
    assert_eq!(actual, expected);
}

#[test]
fn a_client_ends_configuration_with_the_registries_the_server_holds() {
    let mut app = boot(|_| {});
    assert!(
        app.world().get_resource::<CurrentRegistries>().is_none(),
        "world registries are session data, so none exists before a server sends them"
    );
    assert!(app.world().resource::<Blocks>().state_count() > 0);

    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    receive_registries(&mut app, connection, |_| {});

    assert_eq!(
        app.world().get::<ConnectionState>(connection),
        Some(&ConnectionState::Game)
    );
    let received = sent_by(test_registries(), ClientPacks::Known);
    let sent: Vec<String> = received
        .registries
        .iter()
        .map(|(key, _)| key.to_string())
        .chain(received.tags.iter().map(|(key, _)| key.to_string()))
        .collect();
    assert_eq!(
        contents(app.world().resource::<CurrentRegistries>(), &sent),
        contents(test_registries(), &sent)
    );

    let registries = app.world().resource::<CurrentRegistries>();
    let types = registries
        .registry::<DimensionTypeFile>()
        .expect("the dimension type registry is received");
    assert!(!types.values().is_empty());
    for (id, name, _) in types.iter() {
        let dimension = ResourceKeyBuf::<Dimension>::from_location(name.clone());
        let id = Id::checked(id.number(), types.values().len()).unwrap();
        assert!(
            DimensionAttributes::of_dimension(registries, &dimension, id).is_ok(),
            "every dimension type has the environment its sky is built from: {name}"
        );
    }

    set_connection_state(&mut app, connection, ConnectionState::Configuration);
    assert!(
        app.world().get_resource::<CurrentRegistries>().is_none(),
        "a new configuration phase removes the tables of the registries"
    );
    receive_configuration(&mut app, connection, Configuration::default());
    assert_eq!(
        contents(app.world().resource::<CurrentRegistries>(), &sent),
        contents(test_registries(), &sent),
        "a later configuration without registry data keeps the registries and their tags"
    );
}

#[test]
fn the_enabled_features_of_a_connection_are_those_of_its_last_packet() {
    let mut app = boot(|_| {});
    let flags = |flags: &[ResourceLocation]| -> EnabledFeatures {
        flags.iter().map(|flag| flag.to_buf()).collect()
    };
    let trade_rebalance = rl!("minecraft:trade_rebalance");
    let both = flags(&[trade_rebalance, EnabledFeatures::VANILLA]);
    let received = sent_by(test_registries(), ClientPacks::Known);

    let connection = app.world_mut().spawn(ConnectionState::Configuration).id();
    for (sent, expected) in [
        (None, EnabledFeatures::default()),
        (Some(both.clone()), both.clone()),
        (None, both),
        (Some(flags(&[])), flags(&[])),
    ] {
        set_connection_state(&mut app, connection, ConnectionState::Configuration);
        receive_configuration(
            &mut app,
            connection,
            Configuration {
                enabled_features: sent.clone(),
                ..configuration_of(&received)
            },
        );
        let last = app.world().get::<LastConfiguration>(connection).unwrap();
        assert_eq!(last.enabled_features, expected, "after the packet {sent:?}");
    }
}

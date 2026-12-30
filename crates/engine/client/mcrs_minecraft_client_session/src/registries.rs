use std::path::Path;
use std::sync::Arc;

use bevy::app::{App, Plugin, Update};
use bevy::asset::AssetServer;
use bevy::asset::io::AssetSourceId;
use bevy::ecs::schedule::SystemSet;
use bevy::log::{error, info};
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks, LoadReport};
use mcrs_minecraft_client_connection::{
    ClientNetworkSystems, ConnectionEnd, ConnectionEnded, RegistriesReceived,
    close_connection_later, finish_configuration,
};
use mcrs_minecraft_datapack::{DirectoryPacks, PackSource, read_vanilla};
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_registries::{
    BlockLoadError, WorldClockPlugin, load_block_definitions, load_item_definitions, load_items,
};
use mcrs_minecraft_environment::Timeline;
use mcrs_minecraft_environment::{ClockTimeMarkers, WorldClocks};
use mcrs_minecraft_game_registries::registries::Reports;
use mcrs_minecraft_game_registries::registries::declarations;
use mcrs_minecraft_inventory_client::InventoryClientPlugin;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_registries::item_table_inputs::ItemTableInputs;
use mcrs_minecraft_item_registries::loaded_items::LoadedItems;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_network::join::Configuration;
use mcrs_minecraft_player_holders::PlayerHoldersPlugin;
use mcrs_minecraft_protocol::configuration::{
    ClientboundFinishConfiguration, ClientboundRegistryData,
};
use mcrs_minecraft_protocol::{ConnectionState, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundUpdateTags;
use mcrs_minecraft_registries::{CurrentRegistries, Diagnostics, Registries, RegistriesBuilder};
use mcrs_minecraft_registry_receive::{Received, receive};
use mcrs_minecraft_resource::EnabledFeatures;

use crate::collision_tables::{ClientPhysicsTables, build_collision_tables};
use crate::joined_game::{JoinedGamePlugin, PlayPhase};
use crate::receive_error::ReceiveError;
use crate::received::{received, received_tags};
use crate::session::session_boundary;

const REPORTS: Reports<'static> = Reports {
    datapack: include_bytes!("../../../../../assets/mcrs/reports/datapack.json"),
    registries: include_bytes!("../../../../../assets/mcrs/reports/registries.json"),
};

#[derive(Resource)]
pub struct LocalCorpus(DirectoryPacks);

#[derive(Component, Default)]
pub struct LastConfiguration {
    pub received: Received,
    pub enabled_features: EnabledFeatures,
    pub vanilla_known: bool,
}

impl LastConfiguration {
    fn next(
        previous: Option<&Self>,
        configuration: &Configuration,
    ) -> mcrs_minecraft_protocol::Result<Self> {
        let kept = previous.filter(|_| configuration.registry_data.is_empty());
        Ok(Self {
            received: received(
                configuration,
                kept.map(|last| last.received.clone()).unwrap_or_default(),
            )?,
            enabled_features: configuration
                .enabled_features
                .clone()
                .or_else(|| previous.map(|last| last.enabled_features.clone()))
                .unwrap_or_default(),
            vanilla_known: kept.map_or(configuration.vanilla_known, |last| last.vanilla_known),
        })
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionSet {
    Clear,
    Derive,
}

#[derive(Resource, Default)]
pub(crate) struct ItemTableCache(pub(crate) Option<BakedItemTable>);

pub(crate) struct BakedItemTable {
    pub(crate) inputs: ItemTableInputs,
    pub(crate) table: ItemTable,
}

#[derive(Default)]
pub struct ClientRegistriesPlugin {
    pub local_corpus: Option<DirectoryPacks>,
    pub defer_definitions: bool,
}

#[derive(Resource)]
struct PendingBlocks(Task<Result<(BlockDefinitions, LoadReport), BlockLoadError>>);

impl Plugin for ClientRegistriesPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ItemPlugin>() {
            app.add_plugins(ItemPlugin);
        }
        if !app.is_plugin_added::<PlayerHoldersPlugin>() {
            app.add_plugins(PlayerHoldersPlugin);
        }
        if !app.is_plugin_added::<InventoryClientPlugin>() {
            app.add_plugins(InventoryClientPlugin);
        }
        if !app.is_plugin_added::<JoinedGamePlugin>() {
            app.add_plugins(JoinedGamePlugin);
        }
        app.add_plugins(WorldClockPlugin)
            .init_resource::<ItemTableCache>()
            .add_message::<ConnectionEnded>()
            .configure_sets(
                Update,
                (
                    SessionSet::Clear.after(ClientNetworkSystems::Receive),
                    SessionSet::Derive.after(SessionSet::Clear),
                ),
            )
            .add_systems(
                Update,
                (
                    clear_derived_tables
                        .in_set(SessionSet::Clear)
                        .run_if(session_boundary),
                    (derive_clock_markers, build_collision_tables)
                        .in_set(SessionSet::Derive)
                        .run_if(resource_exists_and_changed::<CurrentRegistries>),
                ),
            )
            .add_observer(load_server_registries)
            .add_observer(replace_server_tags)
            .add_systems(
                First,
                insert_pending_blocks.run_if(resource_exists::<PendingBlocks>),
            )
            .configure_sets(
                Update,
                ClientNetworkSystems::Deliver.run_if(resource_exists::<Blocks>),
            );
        crate::session::add_observers(app);
        crate::pong::add_observers(app);
    }

    fn finish(&self, app: &mut App) {
        let assets = app.world().resource::<AssetServer>().clone();
        check_corpus_version(&assets).unwrap_or_else(|error| refuse(&error));
        if self.defer_definitions {
            app.insert_resource(PendingBlocks(
                AsyncComputeTaskPool::get().spawn(async move { load_block_definitions(&assets) }),
            ));
        } else {
            let loaded = load_block_definitions(&assets);
            app.insert_resource(adopt(loaded));
        }
        if let Some(corpus) = &self.local_corpus {
            app.insert_resource(LocalCorpus(corpus.clone()));
        }
    }
}

fn adopt(loaded: Result<(BlockDefinitions, LoadReport), BlockLoadError>) -> Blocks {
    let (definitions, report) = loaded.unwrap_or_else(|error| refuse(&error));
    info!(
        blocks = definitions.blocks().len(),
        states = report.states,
        permutations = report.permutations,
        shapes = report.shapes,
        bytes = report.table_bytes,
        elapsed = ?report.elapsed,
        "loaded block definitions"
    );
    Blocks(Arc::new(definitions))
}

fn insert_pending_blocks(mut pending: ResMut<PendingBlocks>, mut commands: Commands) {
    if let Some(loaded) = check_ready(&mut pending.0) {
        commands.remove_resource::<PendingBlocks>();
        commands.insert_resource(adopt(loaded));
    }
}

fn refuse<E: std::fmt::Display>(error: &E) -> ! {
    error!("the registries are unusable:\n{error}");
    std::process::exit(1)
}

pub fn load_registries(
    configuration: &LastConfiguration,
    corpus: Option<&LocalCorpus>,
) -> Result<(Registries, Diagnostics), ReceiveError> {
    let builder = RegistriesBuilder::new(declarations(REPORTS, Vec::new())?)
        .map_err(ReceiveError::Registries)?;
    let vanilla = corpus.filter(|_| configuration.vanilla_known);
    let read = vanilla.map(|corpus| {
        let source: &dyn PackSource = &corpus.0;
        move |path: &str| read_vanilla(source, path)
    });
    receive(builder, &configuration.received, read).map_err(ReceiveError::Registries)
}

fn install(
    (registries, _): (Registries, Diagnostics),
    (assets, blocks): (&AssetServer, &Blocks),
    (cache, current): (&ItemTableCache, Option<&ItemTable>),
    mut commands: Commands<'_, '_>,
) -> Result<(), ReceiveError> {
    let inputs = ItemTableInputs::of(&registries);
    let reused = cache
        .0
        .as_ref()
        .filter(|baked| baked.inputs == inputs)
        .map(|baked| baked.table);
    let LoadedItems { definitions, table } = match reused {
        Some(table) => load_item_definitions(assets, &registries, &table, blocks)
            .map(|definitions| LoadedItems { definitions, table }),
        None => load_items(assets, &registries, blocks),
    }
    .map_err(ReceiveError::Items)?;
    info!(
        items = definitions.len(),
        rebaked = reused.is_none(),
        "derived the item table from the session registries"
    );
    commands.insert_resource(Items(Arc::new(definitions)));
    if reused.is_none() || current.is_none() {
        commands.insert_resource(table);
    }
    if reused.is_none() {
        commands.insert_resource(ItemTableCache(Some(BakedItemTable { inputs, table })));
    }
    commands.insert_resource(CurrentRegistries::new(registries));
    Ok(())
}

fn load_server_registries(
    event: On<RegistriesReceived>,
    connections: Query<&LastConfiguration>,
    corpus: Option<Res<LocalCorpus>>,
    assets: Res<AssetServer>,
    blocks: Res<Blocks>,
    (cache, current): (Res<ItemTableCache>, Option<Res<ItemTable>>),
    mut commands: Commands,
) {
    let previous = connections.get(event.entity).ok();
    let configuration = match LastConfiguration::next(previous, &event.configuration) {
        Ok(configuration) => configuration,
        Err(error) => {
            close_connection_later(
                commands.reborrow(),
                event.entity,
                ConnectionEnd::PacketError {
                    packet: ClientboundRegistryData::NAME,
                    cause: format!("{error:#}"),
                },
            );
            return;
        }
    };
    let installed = load_registries(&configuration, corpus.as_deref()).and_then(|loaded| {
        install(
            loaded,
            (&assets, &blocks),
            (&cache, current.as_deref()),
            commands.reborrow(),
        )
    });
    match installed {
        Ok(()) => {
            commands.entity(event.entity).insert(configuration);
            finish_configuration(commands.reborrow(), event.entity);
        }
        Err(error) => close_connection_later(
            commands.reborrow(),
            event.entity,
            ConnectionEnd::PacketError {
                packet: ClientboundFinishConfiguration::NAME,
                cause: error.to_string(),
            },
        ),
    }
}

fn replace_server_tags(
    event: On<mcrs_minecraft_engine_packet_events::Received<ClientboundUpdateTags<'static>>>,
    mut connections: Query<&mut LastConfiguration>,
    corpus: Option<Res<LocalCorpus>>,
    assets: Res<AssetServer>,
    blocks: Res<Blocks>,
    (cache, current): (Res<ItemTableCache>, Option<Res<ItemTable>>),
    mut commands: Commands,
) {
    let Some(update) = event.packet() else {
        return;
    };
    let Ok(mut last) = connections.get_mut(event.entity) else {
        close_connection_later(
            commands.reborrow(),
            event.entity,
            ConnectionEnd::PacketError {
                packet: ClientboundUpdateTags::NAME,
                cause: "the server sent tags before its registries".to_owned(),
            },
        );
        return;
    };
    last.received
        .replace_members(received_tags(update.registries));
    let installed = load_registries(&last, corpus.as_deref()).and_then(|loaded| {
        install(
            loaded,
            (&assets, &blocks),
            (&cache, current.as_deref()),
            commands.reborrow(),
        )
    });
    if let Err(error) = installed {
        close_connection_later(
            commands.reborrow(),
            event.entity,
            ConnectionEnd::PacketError {
                packet: ClientboundUpdateTags::NAME,
                cause: error.to_string(),
            },
        );
    }
}

fn check_corpus_version(assets: &AssetServer) -> Result<(), String> {
    let source = assets
        .get_source(AssetSourceId::Default)
        .map_err(|error| error.to_string())?;
    let path = Path::new("minecraft/version.json");
    let bytes = bevy::tasks::block_on(mcrs_minecraft_assets::asset::read_whole(
        source.reader(),
        path,
    ))
    .map_err(|error| format!("{}: {error}", path.display()))?;
    mcrs_minecraft_core::check_corpus_version(&bytes)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn clear_derived_tables(
    mut clocks: ResMut<WorldClocks>,
    connections: Query<Entity, With<ConnectionState>>,
    mut commands: Commands,
) {
    commands.remove_resource::<CurrentRegistries>();
    commands.remove_resource::<Items>();
    commands.remove_resource::<ItemTable>();
    commands.remove_resource::<ClockTimeMarkers>();
    commands.remove_resource::<ClientPhysicsTables>();
    if !clocks.is_empty() {
        *clocks = WorldClocks::default();
    }
    for connection in &connections {
        commands.entity(connection).remove::<PlayPhase>();
    }
}

fn derive_clock_markers(registries: Res<CurrentRegistries>, mut commands: Commands) {
    let Some(timelines) = registries.registry::<Timeline>() else {
        error!("the session registries hold no timelines to read time markers from");
        commands.remove_resource::<ClockTimeMarkers>();
        return;
    };
    commands.insert_resource(ClockTimeMarkers::new(timelines.values()));
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use bevy::asset::AssetPlugin;
    use bevy::ecs::change_detection::Tick;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use mcrs_minecraft_block::definition::Blocks;
    use mcrs_minecraft_item_registries::registry_names::RegistryNames;
    use mcrs_minecraft_item_stack::Kind;
    use mcrs_minecraft_item_stack::Prototype;
    use mcrs_minecraft_item_stack::Prototypes;
    use mcrs_minecraft_item_stack_fixtures::report_names;
    use mcrs_minecraft_item_table::ItemTable;
    use mcrs_minecraft_registries::{ClientPacks, Diagnostics, Registries};
    use mcrs_minecraft_registry_fixtures::{
        load_received, sent_by, test_item_table, test_registries,
    };

    use super::{
        ClientRegistriesPlugin, ItemTableCache, LastConfiguration, REPORTS, install,
        load_registries,
    };

    static WITHOUT_ONE_BLOCK_TAG: LazyLock<Registries> = LazyLock::new(|| {
        let mut received = sent_by(test_registries(), ClientPacks::Unknown);
        let (_, block_tags) = received
            .tags
            .iter_mut()
            .find(|(registry, _)| *registry == "minecraft:block")
            .unwrap();
        block_tags.pop().unwrap();
        load_received(REPORTS, &received, None).unwrap().0
    });

    #[test]
    fn the_client_gets_every_table_and_tag_of_the_reports_from_the_server() {
        let configuration = LastConfiguration {
            received: sent_by(test_registries(), ClientPacks::Unknown),
            ..LastConfiguration::default()
        };
        let (registries, _) = load_registries(&configuration, None).unwrap();
        let items = test_item_table();
        let names = RegistryNames::new(&registries, &items);
        assert_eq!(
            report_names().unwrap().differences(&names),
            Vec::<String>::new()
        );
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Table {
        Reused,
        Reinserted,
        Baked,
    }

    struct Installed {
        prototype: *const Prototype,
        changed: Tick,
    }

    fn install_session(app: &mut App, registries: &Registries) -> Installed {
        let registries = registries.clone();
        app.world_mut()
            .run_system_once(
                move |assets: Res<AssetServer>,
                      blocks: Res<Blocks>,
                      cache: Res<ItemTableCache>,
                      current: Option<Res<ItemTable>>,
                      mut commands: Commands| {
                    install(
                        (registries.clone(), Diagnostics::default()),
                        (&assets, &blocks),
                        (&cache, current.as_deref()),
                        commands.reborrow(),
                    )
                    .unwrap();
                },
            )
            .unwrap();
        app.world_mut().increment_change_tick();
        let table = app.world().resource_ref::<ItemTable>();
        Installed {
            prototype: table.prototypes().prototype(Kind(1)).unwrap(),
            changed: table.last_changed(),
        }
    }

    struct Case {
        name: &'static str,
        second: &'static Registries,
        expected: Table,
    }

    #[test]
    fn a_second_install_reuses_the_baked_table_only_for_equal_inputs() {
        let cases = [
            Case {
                name: "the same registries",
                second: test_registries(),
                expected: Table::Reused,
            },
            Case {
                name: "one block tag less",
                second: &WITHOUT_ONE_BLOCK_TAG,
                expected: Table::Baked,
            },
        ];
        for case in cases {
            let mut app = App::new();
            app.add_plugins((
                TaskPoolPlugin::default(),
                AssetPlugin {
                    watch_for_changes_override: Some(false),
                    ..Default::default()
                },
                ClientRegistriesPlugin::default(),
            ));
            app.finish();
            app.cleanup();

            let first = install_session(&mut app, test_registries());
            let second = install_session(&mut app, case.second);

            let table = if first.prototype != second.prototype {
                Table::Baked
            } else if first.changed != second.changed {
                Table::Reinserted
            } else {
                Table::Reused
            };
            assert_eq!(table, case.expected, "{}", case.name);
        }
    }

    #[test]
    fn deferred_block_definitions_arrive_after_finish_and_not_before() {
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                watch_for_changes_override: Some(false),
                ..Default::default()
            },
            ClientRegistriesPlugin {
                defer_definitions: true,
                ..default()
            },
        ));
        app.finish();
        app.cleanup();
        assert!(app.world().get_resource::<Blocks>().is_none());

        let started = std::time::Instant::now();
        while app.world().get_resource::<Blocks>().is_none() {
            assert!(
                started.elapsed() < std::time::Duration::from_secs(60),
                "the block definitions never arrived"
            );
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.world().resource::<Blocks>().state_count() > 0);
    }
}

use std::fs;
use std::path::PathBuf;

use bevy::prelude::*;
use mcrs_minecraft_client_chat::ClientChatPlugin;
use mcrs_minecraft_client_column_cache::ColumnCachePlugin;
use mcrs_minecraft_client_connection::ClientNetworkPlugin;
use mcrs_minecraft_client_entity::ClientEntityPlugin;
use mcrs_minecraft_client_local_server::LocalServerPlugin;
use mcrs_minecraft_client_local_server::test_support::{self, ServerAnswers};
use mcrs_minecraft_client_player::ClientPlayerPlugin;
use mcrs_minecraft_client_session::{GAME_CLIENTBOUND, RequestedViewDistance};
use mcrs_minecraft_client_world::GuiTickPlugin;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed};
use mcrs_minecraft_game_mode::{Abilities, GameMode, PlayerGameMode};
use mcrs_minecraft_gui_container::menu_screen_kind::ContainerScreen;
use mcrs_minecraft_gui_container::menu_screen_kind::MenuScreenKind;
use mcrs_minecraft_inventory_client::CreativeScreen;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_save::SaveLock;
use mcrs_minecraft_server_settings::WorldSettings;
use mcrs_minecraft_wire::Bounded;

use crate::boot::boot;
use crate::stacks::{self, Entry, Stack};

pub(crate) fn client() -> App {
    local_client(test_support::offline_server, |_| {})
}

pub(crate) fn local_client(extend_server: fn(&mut App), extra: impl FnOnce(&mut App)) -> App {
    boot(move |app| {
        app.add_plugins((
            ClientNetworkPlugin {
                holds_vanilla_pack: true,
                play: Some(GAME_CLIENTBOUND),
                account: None,
            },
            ColumnCachePlugin::default(),
            ClientPlayerPlugin,
            ClientEntityPlugin,
            GuiTickPlugin,
            ClientChatPlugin {
                command_history: None,
            },
            LocalServerPlugin {
                asset_path: std::fs::canonicalize("../../..")
                    .unwrap()
                    .join("assets")
                    .display()
                    .to_string(),
                data_pack: mcrs_minecraft_client_jar::installed_vanilla()
                    .expect("the vanilla data pack is installed")
                    .clone(),
                ops_file: None,
                username: "Player".to_owned(),
                open_to_lan: false,
                world: WorldSettings::default(),
                extend_server,
            },
        ))
        .init_resource::<Time<Real>>()
        .insert_resource(RequestedViewDistance(2));
        extra(app);
    })
}

pub(crate) fn world_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("mcrs-{name}-{}", std::process::id()));
    fs::remove_dir_all(&folder).ok();
    folder
}

pub(crate) const ENTRIES: std::ops::RangeInclusive<u16> = 9..=45;

pub(crate) struct LocalWorld {
    pub(crate) app: App,
    pub(crate) viewer: Entity,
    folder: PathBuf,
    expected: Vec<Option<Stack>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InventoryScreen {
    Open,
    Closed,
}

impl LocalWorld {
    pub(crate) fn show_inventory(&mut self, screen: InventoryScreen) {
        let viewer = self.viewer;
        self.app
            .world_mut()
            .run_system_cached_with(set_inventory_screen, (viewer, screen))
            .unwrap();
    }

    pub(crate) fn menu_screen(&self) -> Option<MenuScreenKind> {
        let world = self.app.world();
        let menu = world.get::<Menus>(self.viewer)?.open()?;
        let screen = world.entity(menu);
        if screen.contains::<CreativeScreen>() {
            Some(MenuScreenKind::Creative)
        } else if screen.contains::<ContainerScreen>() {
            Some(MenuScreenKind::Container)
        } else {
            None
        }
    }

    pub(crate) fn join(
        name: &str,
        extend_server: fn(&mut App),
        extra: impl FnOnce(&mut App),
    ) -> Self {
        let folder = world_folder(name);
        let mut app = local_client(extend_server, extra);
        test_support::count_server_answers(&mut app);
        test_support::open(&mut app, &folder);
        test_support::update_until(&mut app, test_support::joined);
        test_support::update_until(&mut app, |app| {
            app.world_mut().run_schedule(FixedUpdate);
            app.world().resource::<ServerAnswers>().contents > 0
                && test_support::creative_player(app.world_mut()).is_some()
        });
        test_support::round_trip(&mut app).unwrap();
        let viewer = test_support::creative_player(app.world_mut()).unwrap();
        Self {
            app,
            viewer,
            folder,
            expected: ENTRIES.map(|_| None).collect(),
        }
    }

    pub(crate) fn give(&mut self, entries: &[Entry]) {
        for given in entries {
            let value = stacks::value(self.app.world(), given.stack);
            test_support::give(self.app.world_mut(), self.viewer, given.entry, value).unwrap();
            self.expect(*given);
        }
    }

    pub(crate) fn put_local(&mut self, entries: &[Entry]) {
        for local in entries {
            let value = stacks::value(self.app.world(), local.stack);
            test_support::put_local(self.app.world_mut(), self.viewer, local.entry, value).unwrap();
        }
    }

    pub(crate) fn switch_game_mode(&mut self, game_mode: GameMode) {
        let (app, viewer) = (&mut self.app, self.viewer);
        if app.world().get::<PlayerGameMode>(viewer) == Some(&PlayerGameMode(game_mode)) {
            return;
        }
        test_support::round_trip(app).unwrap();
        let command = match game_mode {
            GameMode::Survival => "gamemode survival",
            GameMode::Creative => "gamemode creative",
            GameMode::Adventure => "gamemode adventure",
            GameMode::Spectator => "gamemode spectator",
        };
        test_support::connection(app.world_mut())
            .unwrap()
            .write_packet(&ServerboundChatCommand {
                command: Bounded(command),
            });
        let creative = game_mode == GameMode::Creative;
        test_support::update_until(app, |app| {
            let world = app.world();
            world.get::<PlayerGameMode>(viewer) == Some(&PlayerGameMode(game_mode))
                && world
                    .get::<Abilities>(viewer)
                    .is_some_and(|abilities| abilities.instant_build == creative)
        });
    }

    pub(crate) fn clear_answers(&mut self) {
        *self.app.world_mut().resource_mut::<ServerAnswers>() = ServerAnswers::default();
    }

    pub(crate) fn assert_after_round_trip(
        &mut self,
        name: &str,
        answers: Option<ServerAnswers>,
        entries: &[Entry],
        carried: Option<Stack>,
    ) {
        test_support::round_trip(&mut self.app).unwrap();
        for entry in entries {
            self.expect(*entry);
        }
        let world = self.app.world();
        if let Some(answers) = answers {
            assert_eq!(
                *world.resource::<ServerAnswers>(),
                answers,
                "{name}: the packets of the server in answer"
            );
        }
        let found: Vec<Option<Stack>> = ENTRIES
            .map(|entry| {
                stacks::stack_at(
                    world,
                    self.viewer,
                    test_support::player_slot(entry).unwrap(),
                )
            })
            .collect();
        assert_eq!(found, self.expected, "{name}: the entries 9 to 45");
        assert_eq!(
            stacks::cursor(world, self.viewer),
            carried,
            "{name}: the cursor"
        );
    }

    fn expect(&mut self, entry: Entry) {
        let index = usize::from(entry.entry - ENTRIES.start());
        *self
            .expected
            .get_mut(index)
            .expect("the test names only the entries 9 to 45") = entry.stack;
    }

    pub(crate) fn leave(mut self) {
        self.app.world_mut().write_message(AppExit::Success);
        self.app.update();
        let lock = SaveLock::take(&self.folder).expect("the server released the world");
        drop(lock);
        fs::remove_dir_all(&self.folder).ok();
    }
}

pub(crate) fn discard_thrown_items(server: &mut App) {
    test_support::offline_server(server);
    server
        .world_mut()
        .get_resource_or_init::<DimensionBuilders>()
        .add(add_item_discard);
}

fn add_item_discard(
    _: &DimensionSeed,
    _: &DimensionBuild<'_>,
    dimension: &mut SubApp,
) -> Result<(), NotInSeed> {
    dimension.add_systems(FixedUpdate, discard_items);
    Ok(())
}

fn discard_items(items: Query<Entity, With<ItemEntity>>, mut commands: Commands) {
    for item in &items {
        commands.entity(item).despawn();
    }
}

fn set_inventory_screen(
    In((viewer, screen)): In<(Entity, InventoryScreen)>,
    players: Query<(&Menus, Option<&Abilities>)>,
    mut commands: Commands,
) {
    let Ok((menus, abilities)) = players.get(viewer) else {
        return;
    };
    let Some(menu) = menus.open() else {
        return;
    };
    match screen {
        InventoryScreen::Open => MenuScreenKind::of(menus, abilities).open(commands.entity(menu)),
        InventoryScreen::Closed => MenuScreenKind::close(commands.entity(menu)),
    }
}

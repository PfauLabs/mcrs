use std::sync::LazyLock;
use std::time::Duration;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_local_world::{ReadWorldList, WorldList};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_render_panorama::PanoramaView;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_save::{ListedLevel, WorldSummary};
use mcrs_minecraft_widget_kernel::WidgetId;
use time::UtcOffset;

use crate::accessibility_settings_screen::AccessibilitySettingsScreen;
use crate::controls_screen::ControlsScreen;
use crate::create_world_screen::{CreateWorldParent, CreateWorldScreen};
use crate::death_screen::DeathScreen;
use crate::delete_world_screen::DeleteWorldScreen;
use crate::disconnected_screen::DisconnectedScreen;
use crate::level_loading_screen::LevelLoadingScreen;
use crate::menu_screens_plugin::MenuScreensPlugin;
use crate::message_screen::{MessageScreen, ScreenMessage};
use crate::mouse_settings_screen::MouseSettingsScreen;
use crate::options_screen::OptionsScreen;
use crate::pause_overlay::PauseOverlay;
use crate::pause_screen::PauseScreen;
use crate::select_world_screen::SelectWorldScreen;
use crate::title_screen::TitleScreen;
use crate::video_settings_screen::VideoSettingsScreen;
use crate::world_list_error_screen::WorldListErrorScreen;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_atlas::GuiAtlasParts;
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_gui_container::inventory_clicks::InventoryClicksPlugin;
use mcrs_minecraft_gui_creative::creative_screen_plugin::CreativeScreenPlugin;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuPlugin;
use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
use mcrs_minecraft_gui_primitives::gui_test_assets::{self, GUI, gui_atlas};
use mcrs_minecraft_gui_render::{BackdropLayer, project_backdrop};
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::GuiScreenPlugin;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::WorldShown;

pub(crate) static ATLAS: LazyLock<GuiAtlasParts> = LazyLock::new(|| gui_atlas(&stitch_requests()));

pub(crate) fn stitch_requests() -> StitchRequests {
    let mut app = App::new();
    app.add_plugins((InventoryClicksPlugin, CreativeScreenPlugin));
    app.world_mut()
        .remove_resource::<StitchRequests>()
        .unwrap_or_default()
}

pub(crate) fn insert_gui_assets(world: &mut World) {
    gui_test_assets::insert_gui_assets(world, &ATLAS);
}

pub(crate) fn game_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        InputPlugin,
        GuiScreenPlugin,
        MenuPlugin,
        MenuDrawPlugin,
        MenuScreensPlugin {
            preselected_world: None,
            utc_offset: UtcOffset::UTC,
            singleplayer: true,
        },
    ))
    .insert_resource(GuiConfig {
        scale: 1,
        cursor: None,
        frozen_ticks: None,
        advanced_tooltips: false,
    })
    .insert_resource(GuiSize {
        width: GUI.width,
        height: GUI.height,
        scale: 1,
        framebuffer: UVec2::new(1280, 720),
    })
    .insert_resource(GuiPointer::default())
    .insert_resource(ClientLanguage::load(ResourceSet::corpus().files()).unwrap())
    .init_resource::<ClientOptions>()
    .init_resource::<Time<Real>>();
    insert_gui_assets(app.world_mut());
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.world_mut().spawn(Player);
    app.insert_resource(WorldShown::Shown);
    app.update();
    app
}

pub(crate) fn add_backdrop(app: &mut App) {
    app.init_resource::<PanoramaView>()
        .add_systems(PostUpdate, project_backdrop.in_set(GuiPhase::Draw));
}

pub(crate) fn backdrop_quads(app: &mut App) -> Vec<GuiQuad> {
    let top = app.world().resource::<ScreenStack>().top().unwrap();
    let world = app.world_mut();
    world
        .query_filtered::<(&ChildOf, &GuiLayer), With<BackdropLayer>>()
        .iter(world)
        .filter(|(parent, _)| parent.parent() == top)
        .flat_map(|(_, layer)| layer.quads().to_vec())
        .collect()
}

pub(crate) fn tap_escape(app: &mut App) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Escape,
            logical_key: Key::Escape,
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

pub(crate) fn click(app: &mut App, x: i32, y: i32) {
    app.world_mut()
        .resource_mut::<GuiPointer>()
        .set_if_neq(GuiPointer::new(IVec2::new(x, y).as_dvec2()));
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

pub(crate) fn top(app: &App) -> Stacked {
    stacked(app).last().copied().unwrap_or(Stacked::Other)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stacked {
    SelectWorld,
    DeleteWorld,
    CreateWorld(CreateWorldParent),
    WorldListError,
    Message(ScreenMessage),
    Title,
    LevelLoading,
    Disconnected,
    Death,
    Pause,
    PauseOverlay,
    Options,
    VideoSettings,
    AccessibilitySettings,
    Controls,
    MouseSettings,
    Other,
}

pub(crate) fn stacked(app: &App) -> Vec<Stacked> {
    let world = app.world();
    let screen = |entity: Entity| {
        let entity = world.entity(entity);
        if entity.contains::<SelectWorldScreen>() {
            Stacked::SelectWorld
        } else if entity.contains::<DeleteWorldScreen>() {
            Stacked::DeleteWorld
        } else if let Some(screen) = entity.get::<CreateWorldScreen>() {
            Stacked::CreateWorld(screen.parent)
        } else if entity.contains::<WorldListErrorScreen>() {
            Stacked::WorldListError
        } else if let Some(MessageScreen(message)) = entity.get::<MessageScreen>() {
            Stacked::Message(*message)
        } else if entity.contains::<TitleScreen>() {
            Stacked::Title
        } else if entity.contains::<LevelLoadingScreen>() {
            Stacked::LevelLoading
        } else if entity.contains::<DisconnectedScreen>() {
            Stacked::Disconnected
        } else if entity.contains::<DeathScreen>() {
            Stacked::Death
        } else if entity.contains::<PauseScreen>() {
            Stacked::Pause
        } else if entity.contains::<PauseOverlay>() {
            Stacked::PauseOverlay
        } else if entity.contains::<OptionsScreen>() {
            Stacked::Options
        } else if entity.contains::<VideoSettingsScreen>() {
            Stacked::VideoSettings
        } else if entity.contains::<AccessibilitySettingsScreen>() {
            Stacked::AccessibilitySettings
        } else if entity.contains::<ControlsScreen>() {
            Stacked::Controls
        } else if entity.contains::<MouseSettingsScreen>() {
            Stacked::MouseSettings
        } else {
            Stacked::Other
        }
    };
    world.resource::<ScreenStack>().iter().map(screen).collect()
}

pub(crate) fn grab_mode(app: &mut App) -> CursorGrabMode {
    app.world_mut()
        .query_filtered::<&CursorOptions, With<PrimaryWindow>>()
        .single(app.world())
        .unwrap()
        .grab_mode
}

pub(crate) fn shown_menu(world: &World) -> Option<&Menu> {
    world
        .try_query_filtered::<&Menu, With<TopScreen>>()?
        .single(world)
        .ok()
}

pub(crate) fn caption(app: &App, widget: WidgetId) -> String {
    let menu = shown_menu(app.world()).unwrap();
    menu.widgets.get(widget).unwrap().caption.clone()
}

pub(crate) fn advance(app: &mut App, ms: u64) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .update_with_duration(Duration::from_millis(ms));
    app.update();
}

pub(crate) fn title_app() -> App {
    let mut app = game_app();
    let player = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().despawn(player);
    app.insert_resource(WorldShown::Hidden);
    app.update();
    app
}

pub(crate) fn world(folder_id: &str, name: &str, locked: bool, world_version: i32) -> WorldSummary {
    WorldSummary {
        folder_id: folder_id.to_owned(),
        last_played: Some(1_794_668_820_000),
        locked,
        level: Some(ListedLevel {
            level_name: name.to_owned(),
            version_name: "1.0".to_owned(),
            world_version,
            storage_version: 19133,
            game_type: 0,
            hardcore: false,
            allow_commands: false,
            experimental: false,
            host: None,
        }),
    }
}

pub(crate) fn world_types() -> Vec<ResourceLocationBuf> {
    ["minecraft:normal", "minecraft:flat", "minecraft:amplified"]
        .map(|name| ResourceLocationBuf::read(name).unwrap())
        .to_vec()
}

pub(crate) fn press(app: &mut App, key_code: KeyCode, logical_key: Key, text: Option<&str>) {
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: text
                .filter(|_| state == ButtonState::Pressed)
                .map(Into::into),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

pub(crate) fn type_text(app: &mut App, text: &str) {
    for letter in text.chars() {
        let letter = letter.to_string();
        let key = Key::Character(letter.as_str().into());
        press(app, KeyCode::KeyA, key, Some(&letter));
    }
}

pub(crate) fn drained<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut()
        .resource_mut::<Messages<M>>()
        .drain()
        .collect()
}

pub(crate) fn read_like_the_store(
    mut reads: MessageReader<ReadWorldList>,
    mut list: ResMut<WorldList>,
) {
    if reads.read().count() > 0 {
        list.set_if_neq(WorldList::Reading);
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::IVec2;
    use mcrs_minecraft_gui_atlas::StitchRequest;
    use mcrs_minecraft_gui_atlas::{BLANK, GUI_TEXTURES, GuiAtlasParts};

    use super::{ATLAS, stitch_requests};
    use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_font;

    #[test]
    fn the_gui_atlas_holds_every_region_and_the_digit_widths() {
        let GuiAtlasParts {
            layout: atlas,
            atlas: image,
            glint,
        } = &*ATLAS;
        for name in GUI_TEXTURES
            .iter()
            .filter(|n| **n != "misc/enchanted_glint_item")
        {
            assert!(atlas.find_region(name).is_some(), "{name}");
        }
        for request in stitch_requests().iter() {
            let region = request.region();
            assert!(atlas.find_region(region).is_some(), "{region}");
            if let StitchRequest::Background { extent, .. } = request {
                assert_eq!(atlas.region(region).size().as_uvec2(), extent, "{region}");
            }
        }
        assert_eq!(
            atlas.region("container/generic_54").size(),
            IVec2::new(176, 222)
        );
        assert_eq!(
            atlas
                .region("container/creative_inventory/tab_items")
                .size(),
            IVec2::new(195, 136)
        );
        assert_eq!(atlas.region("hud/hotbar").size(), IVec2::new(182, 22));
        assert_eq!(
            atlas.region("container/inventory").size(),
            IVec2::new(176, 166)
        );
        assert_eq!(
            atlas.region("container/gamemode_switcher").size(),
            IVec2::new(125, 75)
        );
        assert_eq!(
            atlas.region("gamemode_switcher/slot").size(),
            IVec2::new(26, 26)
        );
        assert_eq!(corpus_font().advance('7', false), 6.0);
        assert_eq!(glint.width(), 128);
        assert!(image.height() <= 2048);
        let blank = atlas.region(BLANK);
        let start = (blank.min.y as usize * image.width() as usize + blank.min.x as usize) * 4;
        let pixels = image.data.as_deref().unwrap();
        assert_eq!(&pixels[start..start + 4], &[255, 255, 255, 255]);
    }
}

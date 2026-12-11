use bevy::prelude::*;
use mcrs_minecraft_client_local_world::{
    CreateWorld, DeleteWorld, OpenLocalWorld, PlayWorld, ReadWorldList, WorldList,
    WorldStoreFailed, WorldTypes,
};
use mcrs_minecraft_client_options::ClientOptions;
use time::UtcOffset;

use crate::create_world_screen::{
    CreateWorldScreen, NewWorldForm, follow_create_world, lay_out_create_world, show_failed_start,
};
use crate::delete_world_screen::{DeleteWorldScreen, follow_delete_world};
use crate::follow_list_answer::follow_list_answer;
use crate::select_world_screen::{
    SelectWorldScreen, follow_select_world, lay_out_select_world, open_world_list,
};
use crate::world_entry::LocalOffset;
use crate::world_list_error_screen::{WorldListErrorScreen, follow_world_list_error};
use crate::world_rows::{PreselectedWorld, project_world_rows};
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuInputSystems;
use mcrs_minecraft_gui_menu::lay_out_widget_screen;
use mcrs_minecraft_gui_menu::{lays_out, spawned_without_menu};
use mcrs_minecraft_gui_scene::GuiPhase;
use mcrs_minecraft_gui_scene::GuiPointerSystems;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::TopScreen;
use mcrs_minecraft_gui_screen::WorldShown;
use mcrs_minecraft_gui_screen::despawn_without_entry;
use mcrs_minecraft_gui_session::{
    MessageScreen, SessionSystems, SingleplayerEntry, show_title_screen,
};

pub struct WorldsPlugin {
    pub preselected_world: Option<String>,
    pub utc_offset: UtcOffset,
    pub singleplayer: bool,
}

impl Plugin for WorldsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PreselectedWorld(self.preselected_world.clone()))
            .insert_resource(LocalOffset(self.utc_offset))
            .init_resource::<WorldList>()
            .init_resource::<WorldTypes>()
            .init_resource::<NewWorldForm>()
            .add_message::<OpenLocalWorld>()
            .add_message::<ReadWorldList>()
            .add_message::<PlayWorld>()
            .add_message::<DeleteWorld>()
            .add_message::<CreateWorld>()
            .add_message::<WorldStoreFailed>()
            .add_observer(despawn_without_entry::<SelectWorldScreen>)
            .add_observer(despawn_without_entry::<CreateWorldScreen>)
            .add_observer(despawn_without_entry::<DeleteWorldScreen>)
            .add_observer(despawn_without_entry::<WorldListErrorScreen>);
        if self.singleplayer {
            app.insert_resource(SingleplayerEntry(open_world_list));
        }
        add_world_screens(app);
    }
}

fn lays_out_world_form<K: Component>() -> impl SystemCondition<()> {
    resource_exists::<GuiAtlasLayout>
        .and_then(resource_exists::<ClientLanguage>)
        .and_then(
            any_match_filter::<(With<K>, Or<(Without<Menu>, Added<TopScreen>)>)>
                .or_else(resource_changed::<GuiSize>)
                .or_else(resource_changed::<ClientLanguage>)
                .or_else(resource_changed::<ClientOptions>)
                .or_else(resource_changed::<WorldShown>)
                .or_else(resource_changed::<NewWorldForm>)
                .or_else(resource_changed::<WorldTypes>),
        )
}

fn add_world_screens(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (
            follow_list_answer
                .run_if(any_match_filter::<(With<SelectWorldScreen>, With<TopScreen>)>)
                .after(SessionSystems)
                .before(lay_out_widget_screen::<MessageScreen>)
                .before(MenuInputSystems),
            (
                lay_out_select_world.run_if(lays_out_world_form::<SelectWorldScreen>()),
                lay_out_create_world.run_if(lays_out_world_form::<CreateWorldScreen>()),
                lay_out_widget_screen::<DeleteWorldScreen>.run_if(lays_out::<DeleteWorldScreen>()),
                lay_out_widget_screen::<WorldListErrorScreen>
                    .run_if(lays_out::<WorldListErrorScreen>()),
            )
                .after(GuiPointerSystems)
                .after(SessionSystems)
                .after(follow_list_answer)
                .before(MenuInputSystems),
            (
                project_world_rows.run_if(
                    any_match_filter::<(With<SelectWorldScreen>, With<TopScreen>, With<Menu>)>
                        .and_then(resource_exists::<GuiAtlasLayout>)
                        .and_then(resource_exists::<ClientLanguage>),
                ),
                show_failed_start.run_if(
                    on_message::<WorldStoreFailed>
                        .and_then(any_match_filter::<(With<Menu>, With<TopScreen>)>),
                ),
                follow_create_world.run_if(
                    any_match_filter::<(With<CreateWorldScreen>, With<TopScreen>, With<Menu>)>,
                ),
                (
                    follow_select_world,
                    follow_delete_world,
                    follow_world_list_error,
                )
                    .run_if(on_message::<MenuEvent>),
            )
                .chain()
                .after(MenuInputSystems)
                .before(show_title_screen),
        ),
    )
    .add_systems(
        PostUpdate,
        (
            lay_out_select_world.run_if(spawned_without_menu::<SelectWorldScreen>()),
            lay_out_create_world.run_if(spawned_without_menu::<CreateWorldScreen>()),
            lay_out_widget_screen::<DeleteWorldScreen>
                .run_if(spawned_without_menu::<DeleteWorldScreen>()),
            lay_out_widget_screen::<WorldListErrorScreen>
                .run_if(spawned_without_menu::<WorldListErrorScreen>()),
        )
            .before(GuiPhase::Draw),
    );
}

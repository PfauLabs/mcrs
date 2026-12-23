use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_local_world::{
    CreateWorld, DeleteWorld, OpenLocalWorld, PlayWorld, ReadWorldList, WorldList,
    WorldStoreFailed, WorldTypes,
};
use mcrs_minecraft_client_options::ClientOptions;
use time::UtcOffset;

use crate::create_world_screen::{
    CreateWorldParent, CreateWorldScreen, NewWorldForm, follow_create_world, lay_out_create_world,
    show_failed_start, spawn_create_world_screen,
};
use crate::delete_world_screen::{DeleteWorldScreen, follow_delete_world};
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

fn follow_list_answer(
    worlds: Res<WorldList>,
    mut form: ResMut<NewWorldForm>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    match &*worlds {
        WorldList::Ready(worlds) if worlds.is_empty() => {
            form.set_if_neq(NewWorldForm::opened(time.elapsed()));
            spawn_create_world_screen(commands.reborrow(), CreateWorldParent::Title);
        }
        WorldList::Unavailable(_) => {
            commands.spawn(WorldListErrorScreen);
        }
        WorldList::Ready(_) | WorldList::Reading => {}
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) mod jar {
        use crate::create_world_screen::CreateWorldParent;
        use mcrs_minecraft_client_local_world::{ReadWorldList, WorldStoreError};
        use mcrs_minecraft_client_widget::WidgetKind;

        use super::super::*;
        use crate::select_world_screen;
        use crate::world_list_error_screen::WorldListErrorScreen;
        use crate::worlds_test_app::{
            Stacked, read_like_the_store, stacked, title_app, top, world,
        };
        use mcrs_minecraft_client_widget::Widget;
        use mcrs_minecraft_gui_fixtures::gui_test_app::{click, shown_menu, tap_escape};
        use mcrs_minecraft_gui_screen::Backdrop;

        pub(crate) fn singleplayer_waits_for_the_answer_to_its_read() {
            let mut app = title_app();
            let rows = |app: &App| {
                let menu = shown_menu(app.world()).unwrap();
                match menu
                    .widgets
                    .get(select_world_screen::LIST)
                    .map(Widget::kind)
                {
                    Some(WidgetKind::SelectionList(list)) => (top(app), list.rows()),
                    _ => (top(app), 0),
                }
            };
            app.add_systems(
                Update,
                read_like_the_store.run_if(on_message::<ReadWorldList>),
            );
            app.insert_resource(WorldList::Ready(Vec::new()));
            click(&mut app, 213, 118);
            assert_eq!(
                (top(&app), app.world().resource::<WorldList>()),
                (Stacked::SelectWorld, &WorldList::Reading)
            );

            let version = mcrs_minecraft_core::VERSION.world_version;
            app.insert_resource(WorldList::Ready(vec![world(
                "new",
                "New World",
                false,
                version,
            )]));
            app.update();
            assert_eq!(rows(&app), (Stacked::SelectWorld, 1));

            app.insert_resource(WorldList::Reading);
            app.update();
            app.insert_resource(WorldList::Ready(Vec::new()));
            app.update();
            assert_eq!(top(&app), Stacked::CreateWorld(CreateWorldParent::Title));

            tap_escape(&mut app);
            click(&mut app, 213, 118);
            app.insert_resource(WorldList::Unavailable(WorldStoreError::Io(
                std::io::ErrorKind::NotADirectory,
            )));
            app.update();
            tap_escape(&mut app);
            let backdrop = app
                .world_mut()
                .query_filtered::<&Backdrop, With<WorldListErrorScreen>>()
                .single(app.world())
                .copied()
                .unwrap();
            assert_eq!(
                (top(&app), backdrop),
                (
                    Stacked::WorldListError,
                    Backdrop::Gradient {
                        top: 0xFF40_2020,
                        bottom: 0xFF50_1010
                    }
                )
            );
            click(&mut app, 213, 150);
            assert_eq!(stacked(&app), [Stacked::Title]);
        }
    }
}

use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_local_world::WorldList;

use crate::create_world_screen::{CreateWorldParent, NewWorldForm, spawn_create_world_screen};
use crate::world_list_error_screen::WorldListErrorScreen;
pub(crate) fn follow_list_answer(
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
mod tests {
    mod jar {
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
        use mcrs_minecraft_gui_primitives::gui_test_app::{click, shown_menu, tap_escape};
        use mcrs_minecraft_gui_screen::Backdrop;

        #[test]
        fn singleplayer_waits_for_the_answer_to_its_read() {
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

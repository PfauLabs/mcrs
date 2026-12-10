use bevy::prelude::*;
use mcrs_minecraft_client_local_world::{DeleteWorld, ReadWorldList};
use mcrs_minecraft_client_widget::WidgetEvent;
use mcrs_minecraft_gui_menu::{MenuEvent, MenuEventKind};

use crate::delete_world_screen::{self, DeleteWorldScreen};

pub(crate) fn follow_delete_world(
    mut events: MessageReader<MenuEvent>,
    screens: Query<&DeleteWorldScreen>,
    mut deletes: MessageWriter<DeleteWorld>,
    mut reads: MessageWriter<ReadWorldList>,
    mut commands: Commands,
) {
    for event in events.read() {
        let Ok(screen) = screens.get(event.screen) else {
            continue;
        };
        match event.kind {
            MenuEventKind::Widget(WidgetEvent::Activated {
                widget: delete_world_screen::DELETE,
                ..
            }) => {
                deletes.write(DeleteWorld {
                    folder_id: screen.folder_id.clone(),
                });
            }
            MenuEventKind::Widget(WidgetEvent::Activated {
                widget: delete_world_screen::CANCEL,
                ..
            })
            | MenuEventKind::CloseRequested => {
                reads.write(ReadWorldList);
            }
            _ => continue,
        }
        commands.entity(event.screen).try_despawn();
    }
}

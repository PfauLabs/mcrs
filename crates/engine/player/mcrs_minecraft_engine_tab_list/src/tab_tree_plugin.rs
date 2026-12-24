use bevy_app::{App, Last, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;

use crate::tab_changes::{TabNodeChanges, TabPlayerChanges};
use crate::tab_node::{
    OutboundTabNode, note_changed_children, note_emptied_parent, note_ended_view, note_moved_node,
    note_new_view, report_tab_nodes, tab_nodes_changed,
};

pub struct TabTreePlugin;

impl Plugin for TabTreePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TabPlayerChanges>();
        app.init_resource::<TabNodeChanges>();
        app.add_message::<OutboundTabNode>();
        app.add_observer(note_moved_node);
        app.add_observer(note_emptied_parent);
        app.add_observer(note_new_view);
        app.add_observer(note_ended_view);
        app.add_systems(
            Last,
            (
                note_changed_children,
                report_tab_nodes.run_if(tab_nodes_changed),
            )
                .chain(),
        );
    }
}

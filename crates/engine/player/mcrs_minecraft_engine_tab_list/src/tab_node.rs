use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, Populated, Query, Res, ResMut};
use bevy_ecs::query::{Has, Or, With};
use mcrs_minecraft_text::Text;

use crate::tab_changes::{TabNodeChanges, TabPlayerChanges};
use crate::tab_look::{TabLook, TabLookParts};
use crate::tab_tree::{
    DefaultTabList, IsTabNode, TabColumn, TabList, TabPlayers, TabText, ViewsList,
};

#[derive(Message, Clone, Debug, PartialEq)]
pub struct OutboundTabNode {
    pub entity: Entity,
    pub node: Option<TabNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabNode {
    pub kind: TabNodeKind,
    pub parent: Option<Entity>,
    pub look: TabLook,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabNodeKind {
    List {
        is_default: bool,
        children: Vec<Entity>,
    },
    Column {
        children: Vec<Entity>,
    },
    Text(Text),
    Players(TabPlayers),
}

type HoldsRows = Or<(With<TabList>, With<TabColumn>)>;

pub(crate) fn note_moved_node(
    moved: On<Insert<ChildOf>>,
    nodes: Query<(), IsTabNode>,
    mut changes: ResMut<TabNodeChanges>,
) {
    if nodes.contains(moved.entity) {
        changes.note(moved.entity);
    }
}

pub(crate) fn note_emptied_parent(
    emptied: On<Remove<Children>>,
    parents: Query<(), HoldsRows>,
    mut changes: ResMut<TabNodeChanges>,
) {
    if parents.contains(emptied.entity) {
        changes.note(emptied.entity);
    }
}

pub(crate) fn note_new_view(insert: On<Insert<ViewsList>>, mut changes: ResMut<TabPlayerChanges>) {
    changes.note(insert.entity);
}

pub(crate) fn note_ended_view(
    remove: On<Remove<ViewsList>>,
    mut changes: ResMut<TabPlayerChanges>,
) {
    changes.note(remove.entity);
}

pub(crate) fn note_changed_children(
    parents: Populated<Entity, (Changed<Children>, HoldsRows)>,
    mut changes: ResMut<TabNodeChanges>,
) {
    for parent in &parents {
        changes.note(parent);
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn tab_nodes_changed(changes: Res<TabNodeChanges>) -> bool {
    !changes.is_empty()
}

pub(crate) fn report_tab_nodes(
    mut changes: ResMut<TabNodeChanges>,
    nodes: Query<
        (
            Has<TabList>,
            Has<DefaultTabList>,
            Has<TabColumn>,
            Option<&TabText>,
            Option<&TabPlayers>,
            Option<&Children>,
            Option<&ChildOf>,
            TabLookParts,
        ),
        IsTabNode,
    >,
    mut reports: MessageWriter<OutboundTabNode>,
) {
    for entity in changes.drain() {
        let node = nodes.get(entity).ok().and_then(
            |(is_list, is_default, is_column, text, players, children, parent, look)| {
                let children = || children.map_or_else(Vec::new, |children| children.to_vec());
                let kind = if is_list {
                    TabNodeKind::List {
                        is_default,
                        children: children(),
                    }
                } else if is_column {
                    TabNodeKind::Column {
                        children: children(),
                    }
                } else if let Some(text) = text {
                    TabNodeKind::Text(text.0.clone())
                } else {
                    TabNodeKind::Players(*players?)
                };
                Some(TabNode {
                    kind,
                    parent: parent.map(ChildOf::parent),
                    look: look.look(),
                })
            },
        );
        reports.write(OutboundTabNode { entity, node });
    }
}

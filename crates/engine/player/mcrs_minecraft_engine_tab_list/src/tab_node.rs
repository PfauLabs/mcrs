use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::lifecycle::{Insert, Remove};
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, Populated, Query, Res, ResMut};
use bevy_ecs::query::{Has, Or, With};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;

use crate::tab_changes::TabNodeChanges;
use crate::tab_look::{TabLook, TabLookParts, list_text};
use crate::tab_tree::{
    DefaultTabList, IsTabNode, OnlyFor, TabColumn, TabLimit, TabList, TabPlayer, TabPlayers,
    TabText,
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
    pub only_for: Option<Uuid>,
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
    Players {
        source: TabSource,
        limit: Option<usize>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabSource {
    Set(TabPlayers),
    One(Uuid),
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
            (Option<&TabPlayers>, Option<&TabPlayer>, Option<&TabLimit>),
            (Option<&Children>, Option<&ChildOf>),
            TabLookParts,
            Option<&OnlyFor>,
        ),
        IsTabNode,
    >,
    profiles: Query<&GameProfile>,
    mut reports: MessageWriter<OutboundTabNode>,
    listed: ListedNames,
) {
    let names = listed.get();
    for entity in changes.drain() {
        let node = nodes.get(entity).ok().and_then(
            |(is_list, is_default, is_column, text, sources, family, look, only_for)| {
                let (set, one, limit) = sources;
                let (children, parent) = family;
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
                    let mut text = text.0.clone();
                    if let Some(names) = &names {
                        list_text(&mut text, names);
                    }
                    TabNodeKind::Text(text)
                } else {
                    let set = set.map(|&set| TabSource::Set(set));
                    TabNodeKind::Players {
                        source: set.or(one.map(|one| TabSource::One(one.0)))?,
                        limit: limit.map(|limit| limit.0),
                    }
                };
                let mut look = look.look();
                if let Some(names) = &names {
                    look.list_tags(names);
                }
                Some(TabNode {
                    kind,
                    parent: parent.map(ChildOf::parent),
                    look,
                    only_for: match only_for {
                        Some(only) => Some(profiles.get(only.0).ok()?.id),
                        None => None,
                    },
                })
            },
        );
        reports.write(OutboundTabNode { entity, node });
    }
}

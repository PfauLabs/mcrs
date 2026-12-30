use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_tab_list::{OutboundTabNode, TabNode, TabNodeKind};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_tab_list::{PlaceId, TooManyColumns};
use rustc_hash::FxHashMap;

use mcrs_minecraft_item_shape::{IdNames, NameIds};

use crate::tab_texts::{Frame, HeldLook, TabTexts};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TabWorld {
    Host,
    Dimension(Entity),
}

impl TabWorld {
    pub(crate) fn node(self, entity: Entity) -> NodeId {
        NodeId {
            world: self,
            entity,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodeId {
    pub(crate) world: TabWorld,
    pub(crate) entity: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ListId {
    Vanilla,
    Tree(NodeId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Faults {
    pub(crate) rows_beside_columns: bool,
    pub(crate) extra_columns: bool,
    pub(crate) no_dimension: bool,
}

impl Faults {
    fn warn_of_new(self, held: Self, list: ListId) {
        if self.rows_beside_columns && !held.rows_beside_columns {
            tracing::warn!(
                ?list,
                "a tab list with columns does not show its other rows"
            );
        }
        if self.extra_columns && !held.extra_columns {
            tracing::warn!(?list, "{TooManyColumns}; the others do not show");
        }
        if self.no_dimension && !held.no_dimension {
            tracing::warn!(
                ?list,
                "a tab list of the host is in no dimension, so its source of the players of the dimension has no rows"
            );
        }
    }
}

#[derive(Debug)]
pub(crate) struct Node {
    pub(crate) place: PlaceId,
    pub(crate) kind: TabNodeKind,
    pub(crate) look: HeldLook,
    pub(crate) only_for: Option<Uuid>,
    parent: Option<Entity>,
    faults: Faults,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Views {
    pub(crate) dimension: Entity,
    pub(crate) in_dimension: Option<Entity>,
    pub(crate) of_session: Option<Entity>,
}

#[derive(Debug, Default)]
pub(crate) struct NodeChange {
    pub(crate) lists: [Option<NodeId>; 2],
    pub(crate) reframed: Option<NodeId>,
    pub(crate) moves_viewers: bool,
}

#[derive(Debug, Default)]
pub(crate) struct TabNodes {
    nodes: FxHashMap<NodeId, Node>,
    defaults: Vec<NodeId>,
    places: u64,
}

impl TabNodes {
    pub(crate) fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub(crate) fn children<'a>(
        &'a self,
        world: TabWorld,
        children: &'a [Entity],
    ) -> impl Iterator<Item = &'a Node> {
        children
            .iter()
            .filter_map(move |&child| self.get(world.node(child)))
    }

    pub(crate) fn list_of(&self, views: &Views) -> ListId {
        let dimension = TabWorld::Dimension(views.dimension);
        let viewed = [
            views.in_dimension.map(|list| dimension.node(list)),
            views.of_session.map(|list| TabWorld::Host.node(list)),
        ];
        viewed
            .into_iter()
            .flatten()
            .find(|list| self.is_list(*list))
            .or_else(|| self.default_of(dimension))
            .or_else(|| self.default_of(TabWorld::Host))
            .map_or(ListId::Vanilla, ListId::Tree)
    }

    pub(crate) fn change(
        &mut self,
        world: TabWorld,
        report: OutboundTabNode,
        texts: &mut TabTexts,
        names: &(impl NameIds + IdNames),
    ) -> NodeChange {
        let id = world.node(report.entity);
        let was_list = self.is_list(id);
        let above = self.list_above(id);
        let Some(TabNode {
            kind,
            parent,
            look,
            only_for,
        }) = report.node
        else {
            if let Some(node) = self.nodes.remove(&id) {
                texts.release(&node.look);
            }
            self.remove_default(id);
            return NodeChange {
                lists: [above, None],
                reframed: None,
                moves_viewers: was_list,
            };
        };
        let mut change = NodeChange::default();
        match self.nodes.get_mut(&id) {
            Some(node) if (&node.kind, node.parent, node.only_for) == (&kind, parent, only_for) => {
                if texts.replace(&mut node.look, &look, names) {
                    change.lists = [above, None];
                }
                change.reframed = above.filter(|list| *list == id);
                return change;
            }
            Some(node) => {
                texts.replace(&mut node.look, &look, names);
                texts.rename(&mut node.look);
                node.kind = kind;
                node.parent = parent;
                node.only_for = only_for;
            }
            None => {
                self.places = self.places.wrapping_add(1);
                let node = Node {
                    place: PlaceId(self.places),
                    kind,
                    look: texts.hold(&look, names),
                    only_for,
                    parent,
                    faults: Faults::default(),
                };
                self.nodes.insert(id, node);
            }
        }
        change.lists = [above, self.list_above(id)];
        let default_moved = if self.is_default(id) {
            self.add_default(id)
        } else {
            self.remove_default(id)
        };
        change.moves_viewers = default_moved || was_list != self.is_list(id);
        change
    }

    pub(crate) fn close(&mut self, world: TabWorld, texts: &mut TabTexts) -> bool {
        let held = self.nodes.len();
        self.nodes.retain(|id, node| {
            let stays = id.world != world;
            if !stays {
                texts.release(&node.look);
            }
            stays
        });
        self.defaults.retain(|list| list.world != world);
        self.nodes.len() != held
    }

    pub(crate) fn frame_of(&self, list: ListId) -> Frame {
        match list {
            ListId::Vanilla => Frame::default(),
            ListId::Tree(id) => self
                .get(id)
                .map_or(Frame::default(), |node| node.look.frame()),
        }
    }

    pub(crate) fn record_faults(&mut self, list: ListId, faults: Faults) {
        if let ListId::Tree(id) = list
            && let Some(node) = self.nodes.get_mut(&id)
        {
            faults.warn_of_new(node.faults, list);
            node.faults = faults;
        }
    }

    fn is_list(&self, id: NodeId) -> bool {
        self.get(id)
            .is_some_and(|node| matches!(node.kind, TabNodeKind::List { .. }))
    }

    fn is_default(&self, id: NodeId) -> bool {
        self.get(id).is_some_and(|node| {
            matches!(
                node.kind,
                TabNodeKind::List {
                    is_default: true,
                    ..
                }
            )
        })
    }

    fn default_of(&self, world: TabWorld) -> Option<NodeId> {
        self.defaults
            .iter()
            .copied()
            .filter(|list| list.world == world)
            .min_by_key(|list| list.entity.index())
    }

    fn add_default(&mut self, id: NodeId) -> bool {
        if self.defaults.contains(&id) {
            return false;
        }
        if let Some(other) = self.default_of(id.world) {
            tracing::warn!(
                list = ?id.entity,
                other = ?other.entity,
                world = ?id.world,
                "one world has two default tab lists; the entity with the lowest index is the default"
            );
        }
        self.defaults.push(id);
        true
    }

    fn remove_default(&mut self, id: NodeId) -> bool {
        let held = self.defaults.len();
        self.defaults.retain(|list| *list != id);
        self.defaults.len() != held
    }

    fn list_above(&self, id: NodeId) -> Option<NodeId> {
        let mut at = id;
        for _ in 0..3 {
            let node = self.get(at)?;
            if matches!(node.kind, TabNodeKind::List { .. }) {
                return Some(at);
            }
            at = id.world.node(node.parent?);
        }
        None
    }
}

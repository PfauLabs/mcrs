use std::cmp::Reverse;

use mcrs_minecraft_tab_list::{
    Audience, Look, PlaceId, PlaceWriter, PlayerRow, RowLatency, TabContent, TooManyColumns,
};

use crate::tab_node::TabNodeKind;
use crate::tab_nodes::{Faults, ListId, Node, NodeId, TabNodes, TabWorld};
use crate::tab_player::TabPlayer;
use crate::tab_texts::{HeldLook, TabTexts};
use crate::tab_tree::TabPlayers;

const ONLINE_PLAYERS: PlaceId = PlaceId(0);

#[derive(Debug)]
pub(crate) struct Fill<'a> {
    pub(crate) list: ListId,
    pub(crate) nodes: &'a TabNodes,
    pub(crate) players: &'a [TabPlayer],
    pub(crate) texts: &'a mut TabTexts,
    pub(crate) rows: &'a mut Vec<PlayerRow>,
    pub(crate) sources: &'a mut Vec<TabPlayers>,
}

impl Fill<'_> {
    pub(crate) fn write(mut self, content: &mut TabContent) -> Faults {
        self.sources.clear();
        let mut faults = Faults::default();
        let list = match self.list {
            ListId::Vanilla => None,
            ListId::Tree(id) => self.nodes.get(id).map(|node| (id, node)),
        };
        let Some((
            id,
            Node {
                kind: TabNodeKind::List { children, .. },
                ..
            },
        )) = list
        else {
            self.write_players(
                ONLINE_PLAYERS,
                None,
                TabPlayers::Everyone,
                &mut content.run(),
            );
            return faults;
        };
        let nodes = self.nodes;
        let children = || {
            let children = children.iter().map(|&child| id.world.node(child));
            children.filter_map(|child| nodes.get(child))
        };
        let is_column = |node: &Node| matches!(node.kind, TabNodeKind::Column { .. });
        if !children().any(is_column) {
            let mut places = content.run();
            for child in children() {
                self.write_place(id, child, &mut places);
            }
        } else {
            let mut columns = content.columns(Look::default());
            for child in children() {
                match &child.kind {
                    TabNodeKind::Column { children } => match columns.column() {
                        Ok(mut places) => {
                            let children = children.iter().map(|&child| id.world.node(child));
                            for child in children.filter_map(|child| nodes.get(child)) {
                                self.write_place(id, child, &mut places);
                            }
                        }
                        Err(TooManyColumns) => faults.extra_columns = true,
                    },
                    TabNodeKind::Text(_) | TabNodeKind::Players(_) => {
                        faults.rows_beside_columns = true;
                    }
                    TabNodeKind::List { .. } => {}
                }
            }
        }
        faults.no_dimension =
            id.world == TabWorld::Host && self.sources.contains(&TabPlayers::Dimension);
        faults
    }

    fn write_place(&mut self, list: NodeId, child: &Node, places: &mut PlaceWriter<'_>) {
        match &child.kind {
            TabNodeKind::Text(text) => {
                let look = Look {
                    name: self.texts.text_name(&child.look, text),
                    latency: child
                        .look
                        .ping()
                        .map_or(RowLatency::default(), RowLatency::Fixed),
                    ..Look::default()
                };
                if let Err(error) = places.text(child.place, Audience::Everyone, look) {
                    tracing::error!(?list, "a text did not enter the tab list: {error}");
                }
            }
            TabNodeKind::Players(set) => {
                self.write_players(child.place, Some(&child.look), *set, places);
            }
            TabNodeKind::List { .. } | TabNodeKind::Column { .. } => {}
        }
    }

    fn write_players(
        &mut self,
        place: PlaceId,
        child: Option<&HeldLook>,
        set: TabPlayers,
        places: &mut PlaceWriter<'_>,
    ) {
        if !self.sources.contains(&set) {
            self.sources.push(set);
        }
        let list = self.list;
        let shown = self
            .players
            .iter()
            .filter(|player| shows(set, list, player));
        self.rows.clear();
        self.rows
            .extend(shown.map(|player| player.row(child, self.texts)));
        self.rows.sort_by_key(|row| Reverse(row.order));
        if let Err(error) = places.players(place, Audience::Everyone, self.rows.drain(..)) {
            tracing::error!(?list, "the players did not enter the tab list: {error}");
        }
    }
}

pub(crate) fn shows(set: TabPlayers, list: ListId, player: &TabPlayer) -> bool {
    match (set, list) {
        (TabPlayers::Everyone, _) => true,
        (TabPlayers::Dimension, ListId::Tree(list)) => {
            list.world == TabWorld::Dimension(player.views.dimension)
        }
        (TabPlayers::Dimension, ListId::Vanilla) => false,
        (TabPlayers::Viewers, list) => player.list == Some(list),
    }
}

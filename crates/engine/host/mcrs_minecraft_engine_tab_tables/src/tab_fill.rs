use std::cmp::{Ordering, Reverse};

use mcrs_minecraft_engine_tab_list::{TabNodeKind, TabPlayers, TabSource};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_tab_list::{
    Audience, Look, PlaceId, PlaceWriter, PlayerRow, RowLatency, TabContent, TooManyColumns,
};
use mcrs_minecraft_text::Text;

use crate::tab_nodes::{Faults, ListId, Node, TabNodes, TabWorld};
use crate::tab_player::{TabPlayer, player_of};
use crate::tab_texts::{HeldLook, TabTexts};

const ONLINE_PLAYERS: PlaceId = PlaceId(0);

#[derive(Clone, Copy, Debug)]
struct PlayersPlace<'a> {
    id: PlaceId,
    audience: Audience,
    look: Option<&'a HeldLook>,
    source: TabSource,
    limit: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SortedRow {
    row: PlayerRow,
    player: usize,
}

#[derive(Debug)]
pub(crate) struct Fill<'a> {
    pub(crate) list: ListId,
    pub(crate) nodes: &'a TabNodes,
    pub(crate) players: &'a [TabPlayer],
    pub(crate) texts: &'a mut TabTexts,
    pub(crate) rows: &'a mut Vec<SortedRow>,
    pub(crate) sources: &'a mut Vec<TabSource>,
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
                look,
                ..
            },
        )) = list
        else {
            let online = PlayersPlace {
                id: ONLINE_PLAYERS,
                audience: Audience::Everyone,
                look: None,
                source: TabSource::Set(TabPlayers::Everyone),
                limit: usize::MAX,
            };
            self.write_players(online, &mut content.run());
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
                self.write_place(child, None, &mut places);
            }
        } else {
            let mut columns = content.columns();
            for child in children() {
                match &child.kind {
                    TabNodeKind::Column { children } => {
                        let blank = Look {
                            latency: fixed(child.look.ping().or(look.ping())),
                            ..Look::default()
                        };
                        match columns.column(blank) {
                            Ok(mut places) => {
                                let children = children.iter().map(|&child| id.world.node(child));
                                for row in children.filter_map(|child| nodes.get(child)) {
                                    self.write_place(row, child.only_for, &mut places);
                                }
                            }
                            Err(TooManyColumns) => faults.extra_columns = true,
                        }
                    }
                    TabNodeKind::Text(_) | TabNodeKind::Players { .. } => {
                        faults.rows_beside_columns = true;
                    }
                    TabNodeKind::List { .. } => {}
                }
            }
        }
        faults.no_dimension = id.world == TabWorld::Host
            && self
                .sources
                .contains(&TabSource::Set(TabPlayers::Dimension));
        faults
    }

    fn write_place(
        &mut self,
        child: &Node,
        column_viewer: Option<Uuid>,
        places: &mut PlaceWriter<'_>,
    ) {
        let audience = match (child.only_for, column_viewer) {
            (None, None) => Audience::Everyone,
            (Some(viewer), Some(other)) if viewer != other => return,
            (Some(viewer), _) | (None, Some(viewer)) => Audience::Only(viewer),
        };
        match &child.kind {
            TabNodeKind::Text(text) => self.write_text(child, audience, text, places),
            &TabNodeKind::Players { source, limit } => {
                let place = PlayersPlace {
                    id: child.place,
                    audience,
                    look: Some(&child.look),
                    source,
                    limit: limit.unwrap_or(usize::MAX),
                };
                self.write_players(place, places);
                if let (TabSource::One(player), Some(name)) = (source, child.look.name())
                    && player_of(self.players, player).is_none()
                {
                    self.write_text(child, audience, name, places);
                }
            }
            TabNodeKind::List { .. } | TabNodeKind::Column { .. } => {}
        }
    }

    fn write_text(
        &mut self,
        child: &Node,
        audience: Audience,
        text: &Text,
        places: &mut PlaceWriter<'_>,
    ) {
        let look = Look {
            name: self.texts.text_name(&child.look, text),
            skin: child.look.skin(),
            latency: fixed(child.look.ping()),
            game_mode: child.look.game_mode().unwrap_or_default(),
            hat: false,
        };
        if let Err(error) = places.text(child.place, audience, look) {
            tracing::error!(list = ?self.list, "a text did not enter the tab list: {error}");
        }
    }

    fn write_players(&mut self, place: PlayersPlace<'_>, places: &mut PlaceWriter<'_>) {
        let source = place.source;
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
        let list = self.list;
        let players = self.players;
        let shown = players.iter().enumerate();
        let shown = shown.filter(|(_, player)| shows(source, list, player));
        self.rows.clear();
        self.rows.extend(shown.map(|(at, player)| SortedRow {
            row: player.row(place.look, self.texts),
            player: at,
        }));
        if self.rows.is_empty() {
            return;
        }
        let rank = |row: &PlayerRow| {
            let spectates = row.look.game_mode == GameMode::Spectator;
            (Reverse(row.order), spectates)
        };
        self.rows.sort_by(|a, b| {
            let by_name = || match (players.get(a.player), players.get(b.player)) {
                (Some(a), Some(b)) => a.compare_names(b),
                _ => Ordering::Equal,
            };
            rank(&a.row).cmp(&rank(&b.row)).then_with(by_name)
        });
        let mut left = place.limit;
        self.rows.retain(|SortedRow { row, .. }| {
            let fits = left > 0;
            if !row.hidden {
                left = left.saturating_sub(1);
            }
            fits
        });
        let rows = self.rows.drain(..).map(|sorted| sorted.row);
        if let Err(error) = places.players(place.id, place.audience, rows) {
            tracing::error!(?list, "the players did not enter the tab list: {error}");
        }
    }
}

fn fixed(ping: Option<i32>) -> RowLatency {
    ping.map_or(RowLatency::default(), RowLatency::Fixed)
}

pub(crate) fn shows(source: TabSource, list: ListId, player: &TabPlayer) -> bool {
    let set = match source {
        TabSource::Set(set) => set,
        TabSource::One(uuid) => return player.uuid == uuid,
    };
    match (set, list) {
        (TabPlayers::Everyone, _) => true,
        (TabPlayers::Dimension, ListId::Tree(list)) => {
            list.world == TabWorld::Dimension(player.views.dimension)
        }
        (TabPlayers::Dimension, ListId::Vanilla) => false,
        (TabPlayers::Viewers, list) => player.list == Some(list),
    }
}

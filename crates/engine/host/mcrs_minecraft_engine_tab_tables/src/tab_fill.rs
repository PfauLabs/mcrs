use std::cmp::Reverse;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_tab_list::{TabNodeKind, TabPlayers, TabSource};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_tab_list::{
    Audience, ColumnWriter, Look, PlaceId, PlaceWriter, RowLatency, TabContent, TooManyColumns,
};
use mcrs_minecraft_text::Text;

use crate::tab_nodes::{Faults, ListId, Node, TabNodes, TabWorld};
use crate::tab_player::{TabPlayer, player_of};
use crate::tab_texts::{HeldLook, TabTexts};
use mcrs_minecraft_item_shape::{IdNames, NameIds};

const ONLINE_PLAYERS: PlaceId = PlaceId(0);

#[derive(Clone, Copy, Debug)]
struct PlayersPlace<'a> {
    id: PlaceId,
    audience: Audience,
    look: Option<&'a HeldLook>,
    source: TabSource,
    limit: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SortedRow {
    order: Reverse<i32>,
    spectates: bool,
    name_place: usize,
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
    pub(crate) fn write(
        mut self,
        content: &mut TabContent,
        names: &(impl NameIds + IdNames),
    ) -> Faults {
        self.sources.clear();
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
            self.write_players(online, &mut content.run(), names);
            return Faults::default();
        };
        let nodes = self.nodes;
        let is_column = |node: &Node| matches!(node.kind, TabNodeKind::Column { .. });
        let mut faults = if nodes.children(id.world, children).any(is_column) {
            self.write_columns(id.world, children, look.ping(), content.columns(), names)
        } else {
            self.write_run(id.world, children, None, &mut content.run(), names);
            Faults::default()
        };
        faults.no_dimension = id.world == TabWorld::Host
            && self
                .sources
                .contains(&TabSource::Set(TabPlayers::Dimension));
        faults
    }

    fn write_columns(
        &mut self,
        world: TabWorld,
        children: &[Entity],
        ping: Option<i32>,
        mut columns: ColumnWriter<'_>,
        names: &(impl NameIds + IdNames),
    ) -> Faults {
        let mut faults = Faults::default();
        let nodes = self.nodes;
        for child in nodes.children(world, children) {
            match &child.kind {
                TabNodeKind::Column { children } => {
                    let blank = Look {
                        latency: fixed(child.look.ping().or(ping)),
                        ..Look::default()
                    };
                    match columns.column(blank) {
                        Ok(mut places) => {
                            self.write_run(world, children, child.only_for, &mut places, names);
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
        faults
    }

    fn write_run(
        &mut self,
        world: TabWorld,
        children: &[Entity],
        column_viewer: Option<Uuid>,
        places: &mut PlaceWriter<'_>,
        names: &(impl NameIds + IdNames),
    ) {
        let nodes = self.nodes;
        for child in nodes.children(world, children) {
            self.write_place(child, column_viewer, places, names);
        }
    }

    fn write_place(
        &mut self,
        child: &Node,
        column_viewer: Option<Uuid>,
        places: &mut PlaceWriter<'_>,
        names: &(impl NameIds + IdNames),
    ) {
        let audience = match (child.only_for, column_viewer) {
            (None, None) => Audience::Everyone,
            (Some(viewer), Some(other)) if viewer != other => return,
            (Some(viewer), _) | (None, Some(viewer)) => Audience::Only(viewer),
        };
        match &child.kind {
            TabNodeKind::Text(text) => self.write_text(child, audience, text, places, names),
            &TabNodeKind::Players { source, limit } => {
                let place = PlayersPlace {
                    id: child.place,
                    audience,
                    look: Some(&child.look),
                    source,
                    limit: limit.unwrap_or(usize::MAX),
                };
                self.write_players(place, places, names);
                if let (TabSource::One(player), Some(name)) = (source, child.look.name())
                    && player_of(self.players, player).is_none()
                {
                    self.write_text(child, audience, name, places, names);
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
        names: &(impl NameIds + IdNames),
    ) {
        let look = Look {
            name: self.texts.text_name(&child.look, text, names),
            skin: child.look.skin(),
            latency: fixed(child.look.ping()),
            game_mode: child.look.game_mode().unwrap_or_default(),
            hat: false,
        };
        if let Err(error) = places.text(child.place, audience, look) {
            tracing::error!(list = ?self.list, "a text did not enter the tab list: {error}");
        }
    }

    fn write_players(
        &mut self,
        place: PlayersPlace<'_>,
        places: &mut PlaceWriter<'_>,
        names: &(impl NameIds + IdNames),
    ) {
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
            order: Reverse(player.order(place.look)),
            spectates: player.shown_game_mode(place.look) == GameMode::Spectator,
            name_place: player.name_place,
            player: at,
        }));
        if self.rows.is_empty() {
            return;
        }
        self.rows.sort_unstable();
        let mut left = place.limit;
        self.rows.retain(|sorted| {
            let fits = left > 0;
            if players
                .get(sorted.player)
                .is_some_and(|player| !player.is_hidden())
            {
                left = left.saturating_sub(1);
            }
            fits
        });
        let rows = self.rows.drain(..).filter_map(|sorted| {
            let player = players.get(sorted.player)?;
            Some(player.row(place.look, self.texts, names))
        });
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

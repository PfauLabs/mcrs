use std::collections::HashSet;

use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_tab_list::{
    Audience, Look, PlaceId, PlaceWriter, PlayerRow, RowEntry, TabContent, TextId,
};
use uuid::Uuid;

use crate::client::{Picture, fill};

pub fn player(id: u64) -> Uuid {
    Uuid::from_u128(u128::from(id))
}

pub fn profile_name(player: Uuid) -> String {
    format!("p{:05}", player.as_u128())
}

pub fn look(name: u64) -> Look {
    Look {
        name: Some(TextId(name)),
        ..Look::default()
    }
}

pub fn row(id: u64, order: i32) -> PlayerRow {
    PlayerRow {
        player: player(id),
        entry: RowEntry::Body,
        order,
        hidden: false,
        look: look(id),
    }
}

pub fn rows(ids: impl IntoIterator<Item = u64>) -> Spot {
    let rows = ids.into_iter().map(|id| row(id, 0)).collect();
    Spot::new(10_000, SpotRows::Players(rows))
}

#[derive(Clone, Debug)]
pub enum SpotRows {
    Text(Look),
    Players(Vec<PlayerRow>),
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub id: u64,
    pub audience: Audience,
    pub rows: SpotRows,
}

impl Spot {
    pub fn new(id: u64, rows: SpotRows) -> Self {
        Self {
            id,
            audience: Audience::Everyone,
            rows,
        }
    }

    pub fn text(name: u64) -> Self {
        Self::new(name, SpotRows::Text(look(name)))
    }

    pub fn at(self, id: u64) -> Self {
        Self { id, ..self }
    }

    pub fn only(self, viewer: u64) -> Self {
        Self {
            audience: Audience::Only(player(viewer)),
            ..self
        }
    }

    fn write(&self, writer: &mut PlaceWriter<'_>) {
        let id = PlaceId(self.id);
        match &self.rows {
            SpotRows::Text(look) => writer.text(id, self.audience, *look).unwrap(),
            SpotRows::Players(rows) => writer
                .players(id, self.audience, rows.iter().copied())
                .unwrap(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Spec {
    Run(Vec<Spot>),
    Columns(Vec<Vec<Spot>>),
}

#[derive(Clone, Debug, Default)]
pub struct Watcher {
    pub id: Uuid,
    pub sees: Vec<Uuid>,
}

impl Watcher {
    pub fn new(id: u64) -> Self {
        Self {
            id: player(id),
            ..Self::default()
        }
    }

    fn is_in(&self, audience: Audience) -> bool {
        match audience {
            Audience::Everyone => true,
            Audience::Only(viewer) => viewer == self.id,
        }
    }
}

impl Spec {
    pub fn spots(&self) -> impl Iterator<Item = &Spot> {
        let columns = match self {
            Self::Run(spots) => std::slice::from_ref(spots),
            Self::Columns(columns) => columns.as_slice(),
        };
        columns.iter().flatten()
    }

    pub fn columns_mut(&mut self) -> &mut [Vec<Spot>] {
        match self {
            Self::Run(spots) => std::slice::from_mut(spots),
            Self::Columns(columns) => columns,
        }
    }

    pub fn write(&self, content: &mut TabContent) {
        match self {
            Self::Run(spots) => {
                let mut writer = content.run();
                spots.iter().for_each(|spot| spot.write(&mut writer));
            }
            Self::Columns(columns) => {
                let mut writer = content.columns();
                for spots in columns {
                    let mut writer = writer.column(Look::default()).unwrap();
                    spots.iter().for_each(|spot| spot.write(&mut writer));
                }
            }
        }
    }

    pub fn picture(&self, watcher: &Watcher) -> Picture {
        let mut real = HashSet::new();
        for private in [false, true] {
            for spot in self.spots().filter(|spot| watcher.is_in(spot.audience)) {
                if let SpotRows::Players(rows) = &spot.rows
                    && private == (spot.audience != Audience::Everyone)
                {
                    let known: HashSet<Uuid> = real.iter().map(|(_, player)| *player).collect();
                    real.extend(
                        rows.iter()
                            .filter(|row| row.entry == RowEntry::Body)
                            .filter(|row| !known.contains(&row.player))
                            .map(|row| (spot.id, row.player)),
                    );
                }
            }
        }
        let shown = |spots: &[Spot], limit: usize| -> Vec<Option<TextId>> {
            let mut drawn = Vec::new();
            for spot in spots.iter().filter(|spot| watcher.is_in(spot.audience)) {
                let rows = match &spot.rows {
                    SpotRows::Text(look) => {
                        drawn.push((spot.id, None, look.name));
                        continue;
                    }
                    SpotRows::Players(rows) => rows,
                };
                let mut run = 0;
                for row in rows {
                    let is_real = real.contains(&(spot.id, row.player));
                    run += usize::from(!is_real);
                    if row.hidden && !watcher.sees.contains(&row.player) {
                        continue;
                    }
                    let spectates = row.look.game_mode == GameMode::Spectator;
                    let key = ((row.order, run), spectates, profile_name(row.player));
                    drawn.push((spot.id, is_real.then_some(key), row.look.name));
                }
            }
            drawn.truncate(limit);
            let same_order = |a: &(u64, Option<((i32, usize), bool, String)>, _),
                              b: &(u64, _, _)| {
                let order =
                    |key: &Option<((i32, usize), bool, String)>| key.as_ref().map(|key| key.0);
                a.0 == b.0 && a.1.is_some() && order(&a.1) == order(&b.1)
            };
            for group in drawn.chunk_by_mut(same_order) {
                group.sort_by(|a, b| a.1.cmp(&b.1));
            }
            drawn.into_iter().map(|(_, _, name)| name).collect()
        };
        match self {
            Self::Run(spots) => fill(shown(spots, usize::MAX)),
            Self::Columns(columns) => {
                let mut picture: Picture = columns.iter().map(|spots| shown(spots, 20)).collect();
                let smallest = [0, 0, 11, 14, 16][columns.len()];
                let height = picture
                    .iter()
                    .map(Vec::len)
                    .max()
                    .unwrap_or(0)
                    .max(smallest);
                picture
                    .iter_mut()
                    .for_each(|rows| rows.resize(height, None));
                picture.retain(|rows| !rows.is_empty());
                picture
            }
        }
    }
}

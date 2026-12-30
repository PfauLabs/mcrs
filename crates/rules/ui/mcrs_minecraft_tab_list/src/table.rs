use alloc::vec::Vec;

use uuid::Uuid;

use crate::columns::{Columns, MAX_HEIGHT};
use crate::content::{Audience, Place, PlaceRows, PlayerRow, Shape, TabContent};
use crate::entry::{EntryName, TabEntry};
use crate::look::{Look, RowLatency};
use crate::made_uuid;
use crate::orders::{Key, OrderScratch, Slot};
use crate::row::{Override, Row};
use crate::standing::{Standing, Standings};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabRows {
    entries: Vec<TabEntry>,
    measured: Vec<MeasuredRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct MeasuredRow {
    player: Uuid,
    at: usize,
}

impl TabRows {
    #[must_use]
    pub fn entries(&self) -> &[TabEntry] {
        &self.entries
    }

    #[must_use]
    pub fn get(&self, uuid: &Uuid) -> Option<&TabEntry> {
        let at = self
            .entries
            .binary_search_by(|entry| entry.uuid.cmp(uuid))
            .ok()?;
        self.entries.get(at)
    }

    pub(crate) fn measured_of(&self, player: &Uuid) -> impl Iterator<Item = &TabEntry> {
        let start = self.measured.partition_point(|row| row.player < *player);
        let rows = self.measured.iter().skip(start);
        rows.take_while(|row| row.player == *player)
            .filter_map(|row| self.entries.get(row.at))
    }

    fn refill(&mut self, entries: impl Iterator<Item = TabEntry>) {
        self.entries.clear();
        self.entries.extend(entries);
        self.entries.sort_unstable_by_key(|entry| entry.uuid);
        self.measured.clear();
        let entries = self.entries.iter().enumerate();
        self.measured
            .extend(entries.filter_map(|(at, entry)| match entry.look.latency {
                RowLatency::MeasuredOf(player) => Some(MeasuredRow { player, at }),
                RowLatency::Fixed(_) => None,
            }));
        self.measured.sort_unstable();
    }

    fn release_spare(&mut self) {
        self.entries.shrink_to_fit();
        self.measured.shrink_to_fit();
    }
}

#[derive(Debug, Default)]
pub struct TabScratch {
    standings: Standings,
    slots: Vec<Slot>,
    orders: OrderScratch,
    own: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
struct HiddenRow {
    player: Uuid,
    row: usize,
}

#[derive(Clone, Copy, Debug)]
struct OwnRow {
    viewer: Uuid,
    hidden: Option<Uuid>,
    row: usize,
}

#[derive(Debug, Default)]
pub struct TabTable {
    slots: Vec<Slot>,
    rows: Vec<Row>,
    common: Vec<usize>,
    hidden: Vec<HiddenRow>,
    own: Vec<OwnRow>,
    columns: Option<Columns>,
    held: TabRows,
    wanted: TabRows,
}

impl TabTable {
    #[must_use]
    pub fn held(&self) -> &TabRows {
        &self.held
    }

    #[must_use]
    pub fn wanted(&self) -> &TabRows {
        &self.wanted
    }

    pub fn commit(&mut self) {
        self.held.entries.clone_from(&self.wanted.entries);
        self.held.measured.clone_from(&self.wanted.measured);
    }

    pub fn release_spare(&mut self) {
        self.slots.shrink_to_fit();
        self.rows.shrink_to_fit();
        self.common.shrink_to_fit();
        self.hidden.shrink_to_fit();
        self.own.shrink_to_fit();
        self.held.release_spare();
        self.wanted.release_spare();
    }

    pub fn compute(&mut self, content: &TabContent, scratch: &mut TabScratch) {
        scratch.standings.mark(content);
        scratch.slots.clear();
        self.rows.clear();
        self.common.clear();
        self.hidden.clear();
        self.own.clear();
        let standings = &scratch.standings.rows;
        let slots = &mut scratch.slots;
        match content.shape {
            Shape::Run => {
                self.columns = None;
                self.push_places(&content.places, content, standings, slots);
            }
            Shape::Columns => {
                let mut columns = self.columns.take().unwrap_or_default();
                columns.clear();
                let ends = content.column_starts.iter().skip(1).map(|next| next.place);
                let ends = ends.chain([content.places.len()]);
                for (column, (start, end)) in content.column_starts.iter().zip(ends).enumerate() {
                    let common_start = self.common.len();
                    let places = content.places.get(start.place..end).unwrap_or_default();
                    self.push_places(places, content, standings, slots);
                    let common = self.common.iter().skip(common_start).copied();
                    columns.push(common, self.rows.len());
                    self.push_blanks(column, start.blank, slots);
                }
                self.columns = Some(columns);
            }
        }
        scratch.orders.assign(&self.slots, slots);
        self.slots.clone_from(slots);
        for row in &mut self.rows {
            row.entry.order = slots.get(row.slot).map_or(0, |slot| slot.order);
        }
        self.hidden
            .sort_unstable_by_key(|row| (row.player, row.row));
        self.own.sort_unstable_by_key(|row| (row.viewer, row.row));
        let rows = &self.rows;
        match &self.columns {
            Some(columns) => self.wanted.refill(columns.shown(rows)),
            None => self.wanted.refill(
                self.common
                    .iter()
                    .filter_map(|row| Some(rows.get(*row)?.entry)),
            ),
        }
    }

    pub(crate) fn overlay(
        &self,
        viewer: Uuid,
        sees: &[Uuid],
        scratch: &mut TabScratch,
        overrides: &mut Vec<Override>,
    ) {
        let own = &mut scratch.own;
        own.clear();
        for player in sees {
            let start = self.hidden.partition_point(|row| row.player < *player);
            let rows = self.hidden.iter().skip(start);
            own.extend(
                rows.take_while(|row| row.player == *player)
                    .map(|row| row.row),
            );
        }
        let start = self.own.partition_point(|row| row.viewer < viewer);
        let rows = self.own.iter().skip(start);
        own.extend(
            rows.take_while(|row| row.viewer == viewer)
                .filter(|row| row.hidden.is_none_or(|player| sees.contains(&player)))
                .map(|row| row.row),
        );
        if own.is_empty() {
            return;
        }
        own.sort_unstable();
        own.dedup();
        if let Some(columns) = &self.columns {
            columns.overlay(own, &self.rows, overrides);
            return;
        }
        let rows = own.iter().filter_map(|row| self.rows.get(*row));
        overrides.extend(rows.map(|row| Override {
            uuid: row.entry.uuid,
            entry: Some(row.entry),
        }));
    }

    fn push_places(
        &mut self,
        places: &[Place],
        content: &TabContent,
        standings: &[Standing],
        slots: &mut Vec<Slot>,
    ) {
        for place in places {
            match &place.rows {
                PlaceRows::Text(look) => {
                    let uuid = made_uuid::of_text(place.id);
                    self.push_row(
                        TabEntry::new(uuid, EntryName::Empty, *look),
                        place.audience,
                        None,
                        slots.len(),
                    );
                    slots.push(Slot::new(Key::Text(place.id), 1));
                }
                PlaceRows::Players(range) => {
                    let standings = standings.get(range.clone()).unwrap_or_default();
                    self.push_players(place, content.players_of(range), standings, slots);
                }
            }
        }
    }

    fn push_players(
        &mut self,
        place: &Place,
        players: &[PlayerRow],
        standings: &[Standing],
        slots: &mut Vec<Slot>,
    ) {
        let mut standings = standings.iter();
        for group in players.chunk_by(|upper, lower| upper.order == lower.order) {
            let mut run = 0_usize;
            for (row, standing) in group.iter().zip(standings.by_ref()) {
                let hidden = row.hidden.then_some(row.player);
                match standing {
                    Standing::Repeated => {}
                    Standing::Made => {
                        let uuid = made_uuid::of_player(place.id, row.player);
                        let entry = TabEntry::new(uuid, EntryName::EmptyOf(row.player), row.look);
                        self.push_row(entry, place.audience, hidden, slots.len());
                        let key = Key::Made {
                            place: place.id,
                            player: row.player,
                        };
                        slots.push(Slot::new(key, 1));
                    }
                    Standing::Real => {
                        let key = |run| Key::Players {
                            place: place.id,
                            order: row.order,
                            run,
                        };
                        let open = run.checked_sub(1).map(key);
                        if let Some(slot) = slots.last_mut().filter(|slot| Some(slot.key) == open) {
                            slot.rows += 1;
                        } else {
                            slots.push(Slot::new(key(run), 1));
                            run += 1;
                        }
                        let entry = TabEntry::new(row.player, EntryName::Player, row.look);
                        self.push_row(entry, place.audience, hidden, slots.len() - 1);
                    }
                }
            }
        }
    }

    fn push_row(&mut self, entry: TabEntry, audience: Audience, hidden: Option<Uuid>, slot: usize) {
        let row = self.rows.len();
        match (audience, hidden) {
            (Audience::Everyone, None) => self.common.push(row),
            (Audience::Everyone, Some(player)) => self.hidden.push(HiddenRow { player, row }),
            (Audience::Only(viewer), hidden) => self.own.push(OwnRow {
                viewer,
                hidden,
                row,
            }),
        }
        self.rows.push(Row { entry, slot });
    }

    fn push_blanks(&mut self, column: usize, look: Look, slots: &mut Vec<Slot>) {
        for row in 0..MAX_HEIGHT {
            let uuid = made_uuid::of_blank(column, row);
            self.rows.push(Row {
                entry: TabEntry::new(uuid, EntryName::Empty, look),
                slot: slots.len(),
            });
            slots.push(Slot::new(Key::Blank { column, row }, 1));
        }
    }
}

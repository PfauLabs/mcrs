use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use mcrs_minecraft_tab_list::{
    Audience, Look, PlaceId, PlayerRow, RowEntry, TabContent, TabDiff, TabPatch, TabRows,
    TabScratch, TabTable, TabViewer, TextId, Viewer,
};
use uuid::Uuid;

const PLAYERS: u64 = 1000;

fn player(id: u64) -> Uuid {
    let (high, low) = (id.wrapping_mul(0x9E37_79B9_7F4A_7C15), id);
    Uuid::from_u64_pair(high, low)
}

fn look(name: u64) -> Look {
    Look {
        name: Some(TextId(name)),
        ..Look::default()
    }
}

fn write(content: &mut TabContent, players: u64, private: Option<u64>) {
    let mut writer = content.run();
    let rows = (0..players).map(|id| PlayerRow {
        player: player(id),
        entry: RowEntry::Body,
        order: 9 - (id * 10 / (PLAYERS + 1)) as i32,
        hidden: false,
        look: look(id),
    });
    let everyone = Audience::Everyone;
    assert!(writer.text(PlaceId(0), everyone, look(0)).is_ok());
    assert!(writer.players(PlaceId(1), everyone, rows).is_ok());
    if let Some(name) = private {
        for id in 0..PLAYERS {
            let audience = Audience::Only(player(id));
            assert!(writer.text(PlaceId(2 + id), audience, look(name)).is_ok());
        }
    }
}

#[derive(Default)]
struct List {
    content: TabContent,
    table: TabTable,
    scratch: TabScratch,
    diff: TabDiff,
    viewers: Vec<TabViewer>,
    patch: TabPatch,
}

impl List {
    fn with_viewers(players: u64, private: Option<u64>) -> Self {
        let mut list = Self::default();
        write(&mut list.content, players, private);
        list.viewers.resize_with(PLAYERS as usize, Default::default);
        list.table.compute(&list.content, &mut list.scratch);
        list.diff.compute(&TabRows::default(), list.table.wanted());
        list.patch();
        list
    }

    fn step(&mut self, players: u64, private: Option<u64>) -> usize {
        write(&mut self.content, players, private);
        self.table.compute(&self.content, &mut self.scratch);
        self.diff.compute(self.table.held(), self.table.wanted());
        self.patch()
    }

    fn patch(&mut self) -> usize {
        let mut sent = 0;
        for (id, viewer) in (0..).zip(&mut self.viewers) {
            let who = Viewer {
                id: player(id),
                sees: &[],
            };
            viewer.patch(
                &who,
                &self.table,
                &self.diff,
                &mut self.scratch,
                &mut self.patch,
            );
            sent += black_box(self.patch.own()).packets().count();
        }
        self.table.commit();
        sent
    }
}

fn table(c: &mut Criterion) {
    let mut content = TabContent::default();
    write(&mut content, PLAYERS, None);
    c.bench_function("full build of 1000 players", |b| {
        b.iter(|| {
            let mut table = TabTable::default();
            let mut diff = TabDiff::default();
            table.compute(&content, &mut TabScratch::default());
            diff.compute(&TabRows::default(), table.wanted());
            diff.changes().packets().count()
        });
    });
    let mut list = List::with_viewers(PLAYERS, None);
    c.bench_function("no change with 1000 viewers", |b| {
        b.iter(|| list.step(PLAYERS, None));
    });
    let mut joined = 0;
    c.bench_function("one join or leave with 1000 viewers", |b| {
        b.iter(|| {
            joined ^= 1;
            list.step(PLAYERS + joined, None)
        });
    });
    let mut list = List::with_viewers(PLAYERS, Some(0));
    c.bench_function("no change with 1000 private rows", |b| {
        b.iter(|| list.step(PLAYERS, Some(0)));
    });
    let mut name = 0;
    c.bench_function("each of 1000 private rows changes", |b| {
        b.iter(|| {
            name += 1;
            list.step(PLAYERS, Some(name))
        });
    });
}

criterion_group!(benches, table);
criterion_main!(benches);

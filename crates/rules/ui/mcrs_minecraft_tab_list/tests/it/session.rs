use std::collections::BTreeSet;

use mcrs_minecraft_tab_list::{
    Changes, Packet, TabContent, TabDiff, TabEntry, TabPatch, TabRows, TabScratch, TabTable,
    TabViewer, TextId, Viewer,
};
use uuid::Uuid;

use crate::client::Client;
use crate::spec::{Spec, Watcher};

#[derive(Debug, Default, PartialEq)]
pub struct Sent {
    pub removed: Vec<Uuid>,
    pub changed: Vec<TabEntry>,
    pub added: Vec<TabEntry>,
}

impl Sent {
    pub fn of(changes: &Changes) -> Self {
        let mut sent = Self::default();
        for packet in changes.packets() {
            match packet {
                Packet::Remove(removed) => sent.removed.extend(removed),
                Packet::Update { changes, .. } => {
                    sent.changed
                        .extend(changes.iter().map(|change| change.entry));
                }
                Packet::Add(added) => sent.added.extend(added),
            }
        }
        sent
    }
}

#[derive(Default)]
pub struct Session {
    pub table: TabTable,
    pub watchers: Vec<Watching>,
    pub diff: TabDiff,
    content: TabContent,
    scratch: TabScratch,
}

pub struct Watching {
    pub watcher: Watcher,
    pub client: Client,
    pub state: TabViewer,
    pub patch: TabPatch,
}

impl Watching {
    pub fn new(watcher: Watcher) -> Self {
        Self {
            watcher,
            client: Client::default(),
            state: TabViewer::default(),
            patch: TabPatch::default(),
        }
    }

    pub fn read(&mut self, table: &TabTable, diff: &TabDiff, scratch: &mut TabScratch) {
        let Watcher { id, sees, kept } = &self.watcher;
        let id = *id;
        let viewer = Viewer { id, sees, kept };
        self.state
            .patch(&viewer, table, diff, scratch, &mut self.patch);
        for packet in diff.changes().packets() {
            if self.patch.takes(&packet) {
                self.client.read(packet);
            }
        }
        for packet in self.patch.own().packets() {
            self.client.read(packet);
        }
    }
}

impl Session {
    pub fn new(spec: &Spec, watchers: Vec<Watcher>) -> Self {
        let mut session = Self::default();
        session.compute(spec);
        session.table.commit();
        for watcher in watchers {
            session.join(Watching::new(watcher), &TabRows::default());
        }
        session.step(spec);
        session
    }

    pub fn compute(&mut self, spec: &Spec) {
        spec.write(&mut self.content);
        self.table.compute(&self.content, &mut self.scratch);
    }

    pub fn join(&mut self, mut watching: Watching, held: &TabRows) {
        self.diff.compute(held, self.table.wanted());
        watching.read(&self.table, &self.diff, &mut self.scratch);
        self.watchers.push(watching);
    }

    pub fn leave(&mut self, to: &TabTable) -> Option<Watching> {
        let mut watching = self.watchers.pop()?;
        self.diff.compute(self.table.held(), to.wanted());
        watching.read(to, &self.diff, &mut self.scratch);
        Some(watching)
    }

    pub fn step(&mut self, spec: &Spec) -> Sent {
        self.compute(spec);
        self.finish(spec)
    }

    pub fn finish(&mut self, spec: &Spec) -> Sent {
        self.diff.compute(self.table.held(), self.table.wanted());
        for watching in &mut self.watchers {
            watching.read(&self.table, &self.diff, &mut self.scratch);
        }
        self.table.commit();
        self.check(spec);
        Sent::of(self.diff.changes())
    }

    fn check(&mut self, spec: &Spec) {
        let mut full = TabDiff::default();
        full.compute(&TabRows::default(), self.table.wanted());
        for watching in &self.watchers {
            let watcher = &watching.watcher;
            assert_eq!(
                watching.client.picture(),
                spec.picture(watcher),
                "{watcher:?} of {spec:?}"
            );
            for kept in &watcher.kept {
                assert!(watching.client.entries.contains_key(&kept.player));
            }
            for entry in watching
                .client
                .entries
                .values()
                .filter(|entry| !entry.listed)
            {
                assert!(watcher.kept.iter().any(|kept| kept.player == entry.uuid));
            }
            let mut joiner = Watching::new(watcher.clone());
            joiner.read(&self.table, &full, &mut self.scratch);
            assert_eq!(joiner.client, watching.client);
        }
    }

    pub fn touched(&mut self, spec: &Spec) -> BTreeSet<Option<TextId>> {
        let held = self.table.held().clone();
        let changes = self.step(spec);
        let removed = changes.removed.iter().filter_map(|uuid| held.get(uuid));
        removed
            .chain(&changes.changed)
            .chain(&changes.added)
            .map(|entry| entry.look.name)
            .collect()
    }
}

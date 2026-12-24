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
    pub unlisted: Vec<Uuid>,
    pub removed: Vec<Uuid>,
    pub changed: Vec<TabEntry>,
    pub added: Vec<TabEntry>,
}

impl Sent {
    pub fn of(changes: &Changes) -> Self {
        let mut sent = Self::default();
        for packet in changes.packets() {
            match packet {
                Packet::Unlist(unlisted) => sent.unlisted.extend(unlisted),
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
        let Watcher { id, sees } = &self.watcher;
        let id = *id;
        let viewer = Viewer { id, sees };
        self.state
            .patch(&viewer, table, diff, scratch, &mut self.patch);
        let held = self.client.clone();
        let shared = diff.changes().packets();
        let shared = shared.filter(|packet| self.patch.takes(packet));
        let mut dropped = Vec::new();
        for packet in shared.chain(self.patch.own().packets()) {
            if let Packet::Unlist(uuids) | Packet::Remove(uuids) = packet {
                dropped.extend(uuids);
            }
            self.client.read(packet);
        }
        for uuid in dropped {
            let profile = |client: &Client| {
                let entry = client.row(uuid)?;
                Some((entry.profile_name, entry.look.skin))
            };
            let kept = profile(&held).is_some() && profile(&held) == profile(&self.client);
            assert!(!kept, "a row that stays goes away for a moment: {uuid}");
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
            let mut joiner = Watching::new(watcher.clone());
            joiner.read(&self.table, &full, &mut self.scratch);
            let rows = |client: &Client| {
                let mut rows: Vec<TabEntry> = client.rows().copied().collect();
                rows.sort_unstable_by_key(|entry| entry.uuid);
                rows
            };
            assert_eq!(rows(&joiner.client), rows(&watching.client));
        }
    }

    pub fn touched(&mut self, spec: &Spec) -> BTreeSet<Option<TextId>> {
        let held = self.table.held().clone();
        let changes = self.step(spec);
        let removed = changes.unlisted.iter().chain(&changes.removed);
        let removed = removed.filter_map(|uuid| held.get(uuid));
        removed
            .chain(&changes.changed)
            .chain(&changes.added)
            .map(|entry| entry.look.name)
            .collect()
    }
}

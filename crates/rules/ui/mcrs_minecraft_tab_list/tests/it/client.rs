use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_tab_list::{Change, EntryName, Field, Fields, Packet, TabEntry, TextId};
use uuid::Uuid;

use crate::spec::profile_name;

pub type Picture = Vec<Vec<Option<TextId>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Nothing,
    Unlisted,
    Row,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Client {
    entries: HashMap<Uuid, TabEntry>,
    listed: HashSet<Uuid>,
}

impl Client {
    pub fn read(&mut self, packet: Packet<'_>) {
        match packet {
            Packet::Unlist(players) => {
                for uuid in players {
                    let held = self.entries.get_mut(uuid).unwrap();
                    assert!(self.listed.remove(uuid), "unlisted twice: {uuid}");
                    held.look.game_mode = GameMode::Survival;
                }
            }
            Packet::Remove(removed) => {
                for uuid in removed {
                    assert!(self.entries.remove(uuid).is_some(), "removed twice: {uuid}");
                    self.listed.remove(uuid);
                }
            }
            Packet::Update { fields, changes } => {
                for change in changes {
                    assert_eq!(change.fields, fields);
                    self.update(change);
                }
            }
            Packet::Add(added) => {
                for entry in added {
                    assert_ne!(entry.order, i32::MIN);
                    self.entries.insert(entry.uuid, *entry);
                    assert!(self.listed.insert(entry.uuid), "added twice");
                }
            }
        }
    }

    fn update(&mut self, change: &Change) {
        assert!(self.listed.contains(&change.entry.uuid));
        let held = self.entries.get_mut(&change.entry.uuid).unwrap();
        let wanted = change.entry;
        assert_ne!(wanted.order, i32::MIN);
        assert_ne!(change.fields, Fields::default());
        let has = |field| change.fields.contains(field);
        if has(Field::GameMode) {
            held.look.game_mode = wanted.look.game_mode;
        }
        if has(Field::Latency) {
            held.look.latency = wanted.look.latency;
        }
        if has(Field::Name) {
            held.look.name = wanted.look.name;
        }
        if has(Field::Order) {
            held.order = wanted.order;
        }
        if has(Field::Hat) {
            held.look.hat = wanted.look.hat;
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = &TabEntry> {
        self.listed.iter().map(|uuid| &self.entries[uuid])
    }

    pub fn row(&self, uuid: Uuid) -> Option<&TabEntry> {
        let entry = self.entries.get(&uuid)?;
        self.listed.contains(&uuid).then_some(entry)
    }

    pub fn holds(&self, uuid: Uuid) -> Holds {
        match (
            self.entries.contains_key(&uuid),
            self.listed.contains(&uuid),
        ) {
            (_, true) => Holds::Row,
            (true, false) => Holds::Unlisted,
            (false, false) => Holds::Nothing,
        }
    }

    pub fn picture(&self) -> Picture {
        let key = |entry: &&TabEntry| {
            let name = match entry.profile_name {
                EntryName::Player => profile_name(entry.uuid),
                EntryName::Empty | EntryName::EmptyOf(_) => String::new(),
            };
            let spectates = entry.look.game_mode == GameMode::Spectator;
            (Reverse(entry.order), spectates, name)
        };
        let mut listed: Vec<_> = self.rows().collect();
        listed.sort_by_cached_key(key);
        assert!(
            listed.is_sorted_by(|upper, lower| key(upper) < key(lower)),
            "the client has no fixed order for two rows"
        );
        fill(listed.iter().map(|entry| entry.look.name).collect())
    }
}

pub fn fill(mut rows: Vec<Option<TextId>>) -> Picture {
    rows.truncate(80);
    let columns = rows.chunks(20).len().max(1);
    let height = (1..).find(|height| height * columns >= rows.len()).unwrap();
    rows.chunks(height).map(<[_]>::to_vec).collect()
}

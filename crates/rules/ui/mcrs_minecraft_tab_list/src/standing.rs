use alloc::vec::Vec;

use hashbrown::HashMap;
use uuid::Uuid;

use crate::content::{Audience, PlaceRows, RowEntry, TabContent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Real,
    Made,
    Repeated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Owned {
    viewer: Option<Uuid>,
    player: Uuid,
}

#[derive(Clone, Copy, Debug)]
struct LastPlace {
    place: usize,
    has_entity: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Standings {
    pub(crate) rows: Vec<Standing>,
    last_places: HashMap<Owned, LastPlace>,
}

impl Standings {
    pub(crate) fn mark(&mut self, content: &TabContent) {
        self.last_places.clear();
        self.rows.clear();
        self.rows.resize(content.players.len(), Standing::Real);
        self.mark_where(content, |viewer| viewer.is_none());
        self.mark_where(content, |viewer| viewer.is_some());
    }

    fn mark_where(&mut self, content: &TabContent, wanted: impl Fn(Option<Uuid>) -> bool) {
        for (index, place) in content.places.iter().enumerate() {
            let viewer = match place.audience {
                Audience::Everyone => None,
                Audience::Only(viewer) => Some(viewer),
            };
            let PlaceRows::Players(range) = &place.rows else {
                continue;
            };
            if !wanted(viewer) {
                continue;
            }
            let standings = self.rows.get_mut(range.clone()).unwrap_or_default();
            for (row, standing) in content.players_of(range).iter().zip(standings) {
                let player = row.player;
                let owned = Owned { viewer, player };
                let last = self.last_places.get(&owned).copied();
                if last.is_some_and(|last| last.place == index) {
                    *standing = Standing::Repeated;
                    continue;
                }
                let common = self.last_places.get(&Owned {
                    viewer: None,
                    ..owned
                });
                let taken = last.iter().chain(common).any(|earlier| earlier.has_entity);
                *standing = if taken || row.entry == RowEntry::Made {
                    Standing::Made
                } else {
                    Standing::Real
                };
                let last = LastPlace {
                    place: index,
                    has_entity: taken || *standing == Standing::Real,
                };
                self.last_places.insert(owned, last);
            }
        }
    }
}

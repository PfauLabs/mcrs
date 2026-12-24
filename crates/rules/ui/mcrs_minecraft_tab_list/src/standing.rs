use alloc::vec::Vec;

use hashbrown::HashMap;
use uuid::Uuid;

use crate::content::{Audience, PlaceRows, TabContent};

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

#[derive(Debug, Default)]
pub(crate) struct Standings {
    pub(crate) rows: Vec<Standing>,
    last_place: HashMap<Owned, usize>,
}

impl Standings {
    pub(crate) fn mark(&mut self, content: &TabContent) {
        self.last_place.clear();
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
                *standing = match self.last_place.insert(Owned { viewer, player }, index) {
                    Some(last) if last == index => Standing::Repeated,
                    Some(_) => Standing::Made,
                    None if viewer.is_some()
                        && self.last_place.contains_key(&Owned {
                            viewer: None,
                            player,
                        }) =>
                    {
                        Standing::Made
                    }
                    None => Standing::Real,
                };
            }
        }
    }
}

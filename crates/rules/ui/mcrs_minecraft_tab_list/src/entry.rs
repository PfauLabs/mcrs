use uuid::Uuid;

use crate::look::Look;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryName {
    Player,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabEntry {
    pub uuid: Uuid,
    pub profile_name: EntryName,
    pub look: Look,
    pub order: i32,
    pub listed: bool,
}

impl TabEntry {
    pub(crate) const fn listed(uuid: Uuid, profile_name: EntryName, look: Look) -> Self {
        Self {
            uuid,
            profile_name,
            look,
            order: 0,
            listed: true,
        }
    }

    pub(crate) const fn unlisted(player: Uuid, look: Look) -> Self {
        Self {
            uuid: player,
            profile_name: EntryName::Player,
            look,
            order: 0,
            listed: false,
        }
    }

    pub(crate) fn same_profile(&self, other: &Self) -> bool {
        self.profile_name == other.profile_name && self.look.skin == other.look.skin
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Field {
    GameMode,
    Listed,
    Latency,
    Name,
    Order,
    Hat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fields(u8);

impl Fields {
    #[must_use]
    pub const fn contains(self, field: Field) -> bool {
        self.0 & 1 << field as u8 != 0
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) const fn bit(self) -> u64 {
        1 << self.0
    }

    pub(crate) fn between(held: &TabEntry, wanted: &TabEntry) -> Self {
        let (a, b) = (&held.look, &wanted.look);
        let differences = [
            (Field::GameMode, a.game_mode != b.game_mode),
            (Field::Listed, held.listed != wanted.listed),
            (Field::Latency, a.latency != b.latency),
            (Field::Name, a.name != b.name),
            (Field::Order, held.order != wanted.order),
            (Field::Hat, a.hat != b.hat),
        ];
        Self(differences.iter().fold(0, |bits, &(field, differs)| {
            bits | u8::from(differs) << field as u8
        }))
    }
}

impl FromIterator<Field> for Fields {
    fn from_iter<I: IntoIterator<Item = Field>>(fields: I) -> Self {
        Self(
            fields
                .into_iter()
                .fold(0, |bits, field| bits | 1 << field as u8),
        )
    }
}

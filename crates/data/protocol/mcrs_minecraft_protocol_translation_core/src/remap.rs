use core::fmt;

use crate::data::DOWN;
use crate::data::FROM_NATIVE;
use crate::data::Span;
use crate::data::TO_NATIVE;
use crate::data::UP;
use crate::data::entry;
use crate::direction::Direction;
use crate::schema::Schema;
use crate::schema::{Domain, Registry};
use crate::translate_error::TranslateError;
use mcrs_minecraft_protocol_layout::{Layouts, layouts};

#[derive(Clone, Copy, Debug)]
enum Route {
    Identity { len: u32 },
    Table(&'static [[u8; 2]]),
    Chain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlanError {
    NoTable { schema: Schema, domain: Domain },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTable { schema, domain } => write!(
                f,
                "protocol {} has no table for {domain:?}",
                schema.protocol()
            ),
        }
    }
}

impl core::error::Error for PlanError {}

#[derive(Clone, Copy, Debug)]
pub struct Remap {
    from: Schema,
    to: Schema,
    domain: Domain,
    index: usize,
    route: Route,
}

impl Remap {
    pub fn new(from: Schema, to: Schema, domain: Domain) -> Result<Self, PlanError> {
        let missing = |schema| PlanError::NoTable { schema, domain };
        let index = domain.index().ok_or(missing(from))?;
        let (low, high) = (from.min(to), from.max(to));
        for schema in Schema::all().filter(|schema| low <= *schema && *schema <= high) {
            schema.domain_len(domain).ok_or(missing(schema))?;
        }
        let native = Schema::native();
        let star = |table: &[[Option<Span>; crate::data::SCHEMA_COUNT]], other: Schema| {
            table
                .get(index)
                .and_then(|row| row.get(other.index()).copied().flatten())
                .and_then(Span::entries)
                .map(Route::Table)
                .ok_or(missing(other))
        };
        let route = if from == to {
            Route::Identity {
                len: from.domain_len(domain).ok_or(missing(from))?,
            }
        } else if to == native {
            star(&TO_NATIVE, from)?
        } else if from == native {
            star(&FROM_NATIVE, to)?
        } else if from.index().abs_diff(to.index()) == 1 {
            let table = if from < to { &UP } else { &DOWN };
            table
                .get(index)
                .and_then(|hops| hops.get(low.index()).copied().flatten())
                .and_then(Span::entries)
                .map(Route::Table)
                .ok_or(missing(to))?
        } else {
            Route::Chain
        };
        Ok(Self {
            from,
            to,
            domain,
            index,
            route,
        })
    }

    #[must_use]
    pub fn from(&self) -> Schema {
        self.from
    }

    #[must_use]
    pub fn to(&self) -> Schema {
        self.to
    }

    #[must_use]
    pub fn domain(&self) -> Domain {
        self.domain
    }

    #[inline]
    #[must_use]
    pub fn get(&self, id: u32) -> Option<u32> {
        match self.route {
            Route::Identity { len } => (id < len).then_some(id),
            Route::Table(entries) => entry(entries, id),
            Route::Chain => self.chain(id),
        }
    }

    pub fn map(&self, id: u32) -> Result<u32, TranslateError> {
        self.get(id).ok_or(TranslateError::MissingMapping {
            domain: self.domain,
            id,
        })
    }

    pub fn wire(&self, id: u32) -> Result<i32, TranslateError> {
        i32::try_from(self.map(id)?).map_err(|_| TranslateError::Internal)
    }

    pub fn map_cell(&self, id: u16) -> Result<u16, TranslateError> {
        u16::try_from(self.map(u32::from(id))?).map_err(|_| TranslateError::Internal)
    }

    fn chain(&self, id: u32) -> Option<u32> {
        let (from, to) = (self.from.index(), self.to.index());
        if from < to {
            let hops = UP.get(self.index)?;
            (from..to).try_fold(id, |id, hop| hops.get(hop).copied().flatten()?.get(id))
        } else {
            let hops = DOWN.get(self.index)?;
            (to..from)
                .rev()
                .try_fold(id, |id, hop| hops.get(hop).copied().flatten()?.get(id))
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Remaps {
    pub from: &'static Layouts,
    pub to: &'static Layouts,
    pub block: Remap,
    pub block_state: Remap,
    pub item: Remap,
    pub entity_type: Remap,
    pub data_component_type: Remap,
    pub sound_event: Remap,
    pub particle_type: Remap,
    pub menu: Remap,
    pub mob_effect: Remap,
    pub potion: Remap,
    pub command_argument_type: Remap,
    pub attribute: Option<Remap>,
    pub block_entity_type: Option<Remap>,
    pub custom_stat: Option<Remap>,
    pub map_decoration_type: Option<Remap>,
}

impl Remaps {
    #[must_use]
    pub fn new(from: Schema, to: Schema) -> Option<Self> {
        let registry = |name: &str| {
            Registry::named(name)
                .and_then(|registry| Remap::new(from, to, Domain::Registry(registry)).ok())
        };
        Some(Self {
            from: layouts(from.protocol())?,
            to: layouts(to.protocol())?,
            block: registry("minecraft:block")?,
            block_state: Remap::new(from, to, Domain::BlockState).ok()?,
            item: registry("minecraft:item")?,
            entity_type: registry("minecraft:entity_type")?,
            data_component_type: registry("minecraft:data_component_type")?,
            sound_event: registry("minecraft:sound_event")?,
            particle_type: registry("minecraft:particle_type")?,
            menu: registry("minecraft:menu")?,
            mob_effect: registry("minecraft:mob_effect")?,
            potion: registry("minecraft:potion")?,
            command_argument_type: registry("minecraft:command_argument_type")?,
            attribute: registry("minecraft:attribute"),
            block_entity_type: registry("minecraft:block_entity_type"),
            custom_stat: registry("minecraft:custom_stat"),
            map_decoration_type: registry("minecraft:map_decoration_type"),
        })
    }

    #[must_use]
    pub fn direction(&self) -> Direction {
        if self.from.protocol > self.to.protocol {
            Direction::Down
        } else {
            Direction::Up
        }
    }
}

use std::borrow::Cow;

use glam::DVec3;
use mcrs_command_reader::StringValue;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_trig::wrap_degrees;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Arbitrary,
    Nearest,
    Furthest,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectorKind {
    NearestPlayer,
    AllPlayers,
    RandomPlayer,
    SelfEntity,
    AllEntities,
    NearestEntity,
}

impl SelectorKind {
    const fn players_only(self) -> bool {
        matches!(
            self,
            SelectorKind::NearestPlayer | SelectorKind::AllPlayers | SelectorKind::RandomPlayer
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Target<'a> {
    Name(StringValue<'a>),
    Uuid(Uuid),
    Kind(SelectorKind),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Criteria {
    pub(crate) max_results: Option<u32>,
    pub(crate) includes_entities: bool,
    pub(crate) world_limited: bool,
    pub(crate) order: Order,
    pub(crate) type_limit: Option<EntityType>,
    pub(crate) current_entity: bool,
    pub(crate) alive: bool,
    pub(crate) origin: [Option<f64>; 3],
    pub(crate) size: [Option<f64>; 3],
    pub(crate) distance: Option<MinMaxBounds<f64>>,
    pub(crate) level: Option<MinMaxBounds<i32>>,
    pub(crate) x_rotation: Option<MinMaxBounds<f32>>,
    pub(crate) y_rotation: Option<MinMaxBounds<f32>>,
}

pub(crate) struct KindEntry {
    pub(crate) text: &'static str,
    pub(crate) tooltip: &'static str,
    pub(crate) kind: SelectorKind,
    max_results: Option<u32>,
    order: Order,
}

impl KindEntry {
    pub(crate) fn applied_to(&self, criteria: Criteria) -> Criteria {
        let players = self.kind.players_only();
        let current_entity = self.kind == SelectorKind::SelfEntity;
        Criteria {
            max_results: self.max_results,
            includes_entities: !players,
            order: self.order,
            type_limit: players.then_some(EntityType::Player),
            alive: !players && !current_entity,
            current_entity,
            ..criteria
        }
    }
}

pub(crate) const KINDS: [KindEntry; 6] = [
    KindEntry {
        text: "@p",
        tooltip: "argument.entity.selector.nearestPlayer",
        kind: SelectorKind::NearestPlayer,
        max_results: Some(1),
        order: Order::Nearest,
    },
    KindEntry {
        text: "@a",
        tooltip: "argument.entity.selector.allPlayers",
        kind: SelectorKind::AllPlayers,
        max_results: None,
        order: Order::Arbitrary,
    },
    KindEntry {
        text: "@r",
        tooltip: "argument.entity.selector.randomPlayer",
        kind: SelectorKind::RandomPlayer,
        max_results: Some(1),
        order: Order::Random,
    },
    KindEntry {
        text: "@s",
        tooltip: "argument.entity.selector.self",
        kind: SelectorKind::SelfEntity,
        max_results: Some(1),
        order: Order::Arbitrary,
    },
    KindEntry {
        text: "@e",
        tooltip: "argument.entity.selector.allEntities",
        kind: SelectorKind::AllEntities,
        max_results: None,
        order: Order::Arbitrary,
    },
    KindEntry {
        text: "@n",
        tooltip: "argument.entity.selector.nearestEntity",
        kind: SelectorKind::NearestEntity,
        max_results: Some(1),
        order: Order::Nearest,
    },
];

pub(crate) const SORTS: [(&str, Order); 4] = [
    ("nearest", Order::Nearest),
    ("furthest", Order::Furthest),
    ("random", Order::Random),
    ("arbitrary", Order::Arbitrary),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityBounds {
    pub min: DVec3,
    pub max: DVec3,
}

pub trait Candidate {
    fn uuid(&self) -> Uuid;
    fn name(&self) -> Cow<'_, str>;
    fn entity_type(&self) -> EntityType;
    fn position(&self) -> DVec3;
    fn bounding_box(&self) -> EntityBounds;
    fn yaw(&self) -> f32;
    fn pitch(&self) -> f32;
    fn game_mode(&self) -> Option<GameMode>;
    fn experience_level(&self) -> Option<i32>;
    fn alive(&self) -> bool;
    fn has_tag(&self, tag: &str) -> bool;
    fn has_any_tag(&self) -> bool;
    fn team(&self) -> Option<&str>;
    fn dimension(&self) -> usize;

    fn is_player(&self) -> bool {
        self.entity_type() == EntityType::Player
    }
}

impl Criteria {
    fn in_box<C: Candidate>(&self, candidate: &C, origin: DVec3) -> bool {
        if self.size.iter().all(Option::is_none) {
            return true;
        }
        let size = DVec3::from(self.size.map(|axis| axis.unwrap_or(0.0)));
        let low = origin + size.min(DVec3::ZERO);
        let high = origin + size.max(DVec3::ZERO) + DVec3::ONE;
        let EntityBounds { min, max } = candidate.bounding_box();
        if min == max {
            let position = candidate.position();
            return position.cmpge(low).all() && position.cmple(high).all();
        }
        min.cmplt(high).all() && max.cmpgt(low).all()
    }

    pub(crate) fn passes<C: Candidate>(&self, candidate: &C, origin: DVec3) -> bool {
        if self.alive && !candidate.alive() {
            return false;
        }
        if self
            .type_limit
            .is_some_and(|limit| candidate.entity_type() != limit)
        {
            return false;
        }
        if let Some(level) = &self.level
            && !candidate
                .experience_level()
                .is_some_and(|experience| level.matches(experience))
        {
            return false;
        }
        let pitch = wrap_degrees(candidate.pitch());
        if let Some(MinMaxBounds { min, max }) = self.x_rotation {
            let min = min.map(wrap_degrees);
            let max = max.map(wrap_degrees);
            let inside = match (min, max) {
                (Some(min), Some(max)) if min > max => pitch >= min || pitch <= max,
                _ => min.is_none_or(|m| pitch >= m) && max.is_none_or(|m| pitch <= m),
            };
            if !inside {
                return false;
            }
        }
        if let Some(MinMaxBounds { min, max }) = self.y_rotation {
            let yaw = candidate.yaw().rem_euclid(360.0);
            let min = min.map_or(0.0, |m| m.rem_euclid(360.0));
            let inside = match max.map(|m| m.rem_euclid(360.0)) {
                None => yaw >= min,
                Some(max) if min <= max => yaw >= min && yaw <= max,
                Some(max) => yaw >= min || yaw <= max,
            };
            if !inside {
                return false;
            }
        }
        self.in_box(candidate, origin)
            && self
                .distance
                .as_ref()
                .is_none_or(|distance| distance.matches(origin.distance(candidate.position())))
    }
}

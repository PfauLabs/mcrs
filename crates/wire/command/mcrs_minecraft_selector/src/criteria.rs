use crate::NumericRange;
use mcrs_command_reader::StringValue;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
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
pub struct Criteria {
    pub max_results: Option<u32>,
    pub includes_entities: bool,
    pub world_limited: bool,
    pub order: Order,
    pub type_limit: Option<EntityType>,
    pub current_entity: bool,
    pub alive: bool,
    pub origin: [Option<f64>; 3],
    pub size: [Option<f64>; 3],
    pub distance: Option<NumericRange<f64>>,
    pub level: Option<NumericRange<i32>>,
    pub x_rotation: Option<NumericRange<f32>>,
    pub y_rotation: Option<NumericRange<f32>>,
}

pub struct KindEntry {
    pub text: &'static str,
    pub tooltip: &'static str,
    pub kind: SelectorKind,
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

pub const KINDS: [KindEntry; 6] = [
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

pub const SORTS: [(&str, Order); 4] = [
    ("nearest", Order::Nearest),
    ("furthest", Order::Furthest),
    ("random", Order::Random),
    ("arbitrary", Order::Arbitrary),
];

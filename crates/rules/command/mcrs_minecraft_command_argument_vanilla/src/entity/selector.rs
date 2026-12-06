use mcrs_command_reader::StringValue;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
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

#[derive(Clone, Copy, Debug)]
pub struct Selector<'a> {
    pub target: Target<'a>,
    pub(crate) criteria: Criteria,
    pub(crate) input: &'a str,
    pub(crate) options: Option<usize>,
}

impl Selector<'_> {
    #[must_use]
    pub fn includes_entities(&self) -> bool {
        self.criteria.includes_entities
    }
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

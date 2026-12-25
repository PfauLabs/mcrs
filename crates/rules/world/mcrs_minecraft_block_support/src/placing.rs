use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry, BlockStateFlags};
use mcrs_minecraft_block_behaviour::PlaceRequest;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::{Axis, Direction, Rotation};
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockStateId, StateTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Clicked,
    Adjacent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Replace {
    Never,
    Always,
    AdjacentOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StateRow {
    block: Option<Id<Block>>,
    replace: Replace,
    water_source: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Facing {
    Kept,
    Face,
    Hopper,
    Look,
    Anvil,
    Horizontal,
    LookOpposite,
    HorizontalOpposite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BlockRow {
    first: usize,
    facing: Facing,
    strides: Strides,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Strides {
    half: usize,
    axis: usize,
    facing: usize,
    water: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Factors {
    half: bool,
    axis: bool,
    facing: bool,
    water: bool,
}

impl Factors {
    fn of(entry: &BlockEntry) -> Self {
        let has = |name: &str| entry.properties.index_of(name).is_some();
        Self {
            half: has_value(entry, "type", "double") || has_value(entry, "shape", "inner_left"),
            axis: has("axis"),
            facing: has("facing"),
            water: has("waterlogged"),
        }
    }

    fn counts(self) -> [usize; 4] {
        [
            if self.half { HALVES.len() } else { 1 },
            if self.axis { AXES.len() } else { 1 },
            if self.facing { FACINGS.len() } else { 1 },
            if self.water { WATER.len() } else { 1 },
        ]
    }

    fn strides(self) -> Strides {
        let [_, axis, facing, water] = self.counts();
        Strides {
            half: if self.half { axis * facing * water } else { 0 },
            axis: if self.axis { facing * water } else { 0 },
            facing: if self.facing { water } else { 0 },
            water: usize::from(self.water),
        }
    }
}

const HALVES: [&str; 2] = ["bottom", "top"];
const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
const FACINGS: [Option<Direction>; 7] = [
    None,
    Some(Direction::ALL[0]),
    Some(Direction::ALL[1]),
    Some(Direction::ALL[2]),
    Some(Direction::ALL[3]),
    Some(Direction::ALL[4]),
    Some(Direction::ALL[5]),
];
const WATER: [&str; 2] = ["false", "true"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockPlacing {
    states: StateTable<StateRow>,
    blocks: Box<[Option<BlockRow>]>,
    placed: Box<[BlockStateId]>,
}

impl BlockPlacing {
    #[must_use]
    pub fn bake(definitions: &BlockDefinitions) -> Self {
        let rows = definitions.states().map(|state| StateRow {
            block: definitions.block_index(state),
            replace: replace_of(definitions, state),
            water_source: water_source(definitions, state),
        });
        let states = StateTable::from_rows(rows, |row| {
            (
                row.block.map(Id::number),
                row.replace as u8,
                row.water_source,
            )
        })
        .unwrap_or_default();
        let mut placed = Vec::new();
        let blocks = definitions
            .blocks()
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let block = Id::checked(u16::try_from(index).ok()?, definitions.blocks().len())?;
                if has_value(entry, "half", "upper") || has_value(entry, "part", "head") {
                    return None;
                }
                let first = placed.len();
                let factors = Factors::of(entry);
                placed.extend(choices(entry, factors));
                Some(BlockRow {
                    first,
                    facing: facing_of(block, entry),
                    strides: factors.strides(),
                })
            })
            .collect();
        Self {
            states,
            blocks,
            placed: placed.into_boxed_slice(),
        }
    }

    fn row(&self, state: BlockStateId) -> Option<StateRow> {
        self.states.get(state).copied()
    }

    pub(crate) fn held_block(&self, held: BlockStateId) -> Option<Id<Block>> {
        self.row(held)?.block
    }

    #[must_use]
    pub fn replaceable(&self, state: BlockStateId, held: Id<Block>, spot: Spot) -> bool {
        self.row(state)
            .is_some_and(|row| row.block != Some(held) && replaces(row.block, row.replace, spot))
    }

    pub(crate) fn placed_state(
        &self,
        held: Id<Block>,
        request: &PlaceRequest,
        replaced: BlockStateId,
    ) -> Option<BlockStateId> {
        let row = (*self.blocks.get(held.index())?)?;
        let half = usize::from(upper_half(request));
        let axis = AXES.iter().position(|axis| *axis == request.face.axis())?;
        let facing = facing(row.facing, request);
        let facing = FACINGS.iter().position(|known| *known == facing)?;
        let water = usize::from(self.row(replaced)?.water_source);
        let strides = row.strides;
        let choice = half * strides.half
            + axis * strides.axis
            + facing * strides.facing
            + water * strides.water;
        self.placed.get(row.first.checked_add(choice)?).copied()
    }
}

#[must_use]
pub fn replaceable_beside(definitions: &BlockDefinitions, state: BlockStateId) -> bool {
    replaces(
        definitions.block_index(state),
        replace_of(definitions, state),
        Spot::Adjacent,
    )
}

fn replaces(block: Option<Id<Block>>, replace: Replace, spot: Spot) -> bool {
    block.is_some()
        && match replace {
            Replace::Never => false,
            Replace::Always => true,
            Replace::AdjacentOnly => spot == Spot::Adjacent,
        }
}

fn replace_of(definitions: &BlockDefinitions, state: BlockStateId) -> Replace {
    let block = definitions.block_index(state);
    let always = |yes: bool| if yes { Replace::Always } else { Replace::Never };
    if block == Some(Block::Light.id()) {
        return Replace::AdjacentOnly;
    }
    if block == Some(Block::Snow.id()) {
        let layers = definitions
            .owner(state)
            .and_then(|entry| entry.value_of(state, "layers"));
        return always(layers == Some(&PropertyValue::Int(1)));
    }
    if block == Some(Block::SculkVein.id()) {
        return Replace::Always;
    }
    always(
        definitions
            .state(state)
            .flags
            .contains(BlockStateFlags::REPLACEABLE),
    )
}

fn water_source(definitions: &BlockDefinitions, state: BlockStateId) -> bool {
    definitions
        .state(state)
        .fluid
        .is_some_and(|fluid| fluid.source && fluid.fluid == Fluid::Water.id())
}

fn choices(entry: &BlockEntry, factors: Factors) -> impl Iterator<Item = BlockStateId> + '_ {
    let doubles = has_value(entry, "type", "double");
    let stairs = has_value(entry, "shape", "inner_left");
    let [halves, axes, facings, waters] = factors.counts();
    HALVES.into_iter().take(halves).flat_map(move |half| {
        AXES.into_iter().take(axes).flat_map(move |axis| {
            FACINGS.into_iter().take(facings).flat_map(move |facing| {
                WATER.into_iter().take(waters).map(move |water| {
                    [
                        ("type", doubles.then_some(half)),
                        ("half", stairs.then_some(half)),
                        ("axis", Some(axis.name())),
                        ("facing", facing.as_ref().map(Direction::name)),
                        ("waterlogged", Some(water)),
                    ]
                    .into_iter()
                    .fold(
                        entry.default_state_id,
                        |state, (property, value)| {
                            value
                                .and_then(|value| entry.with_text(state, property, value))
                                .unwrap_or(state)
                        },
                    )
                })
            })
        })
    })
}

fn has_value(entry: &BlockEntry, property: &str, value: &str) -> bool {
    entry
        .with_text(entry.default_state_id, property, value)
        .is_some()
}

fn facing_of(block: Id<Block>, entry: &BlockEntry) -> Facing {
    let attached = ["face", "attachment", "hanging"]
        .iter()
        .any(|property| entry.properties.index_of(property).is_some());
    if attached || entry.properties.index_of("facing").is_none() {
        return Facing::Kept;
    }
    let anvil = [Block::Anvil, Block::ChippedAnvil, Block::DamagedAnvil]
        .iter()
        .any(|anvil| anvil.id() == block);
    let stairs = has_value(entry, "shape", "inner_left");
    if block == Block::EndRod.id() || block == Block::AmethystCluster.id() {
        Facing::Face
    } else if block == Block::Hopper.id() {
        Facing::Hopper
    } else if block == Block::Observer.id() {
        Facing::Look
    } else if anvil {
        Facing::Anvil
    } else if stairs || entry.properties.index_of("in_wall").is_some() {
        Facing::Horizontal
    } else if has_value(entry, "facing", "up") {
        Facing::LookOpposite
    } else {
        Facing::HorizontalOpposite
    }
}

fn horizontal_look(request: &PlaceRequest) -> Direction {
    Direction::from_y_rot(request.yaw)
}

fn look(request: &PlaceRequest) -> Direction {
    if request.pitch < -45.0 {
        Direction::Up
    } else if request.pitch > 45.0 {
        Direction::Down
    } else {
        horizontal_look(request)
    }
}

fn upper_half(request: &PlaceRequest) -> bool {
    match request.face {
        Direction::Up => false,
        Direction::Down => true,
        _ => request.cursor[1] > 0.5,
    }
}

fn facing(rule: Facing, request: &PlaceRequest) -> Option<Direction> {
    let face = request.face;
    Some(match rule {
        Facing::Kept => return None,
        Facing::Face => face,
        Facing::Hopper if face.is_vertical() => Direction::Down,
        Facing::Hopper => face.opposite(),
        Facing::Look => look(request),
        Facing::Anvil => Rotation::Clockwise90.rotate(horizontal_look(request)),
        Facing::Horizontal => horizontal_look(request),
        Facing::LookOpposite => look(request).opposite(),
        Facing::HorizontalOpposite => horizontal_look(request).opposite(),
    })
}

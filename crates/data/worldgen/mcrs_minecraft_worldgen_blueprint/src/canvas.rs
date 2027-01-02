use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::RangeInclusive;

use mcrs_minecraft_core::{Axis, Direction, VERSION};
use mcrs_minecraft_worldgen_feature::template::{
    PaletteState, Template, TemplateBlock, TemplateEntity,
};

use crate::cell::{self, Cell, block, settled, stairs};
use crate::data::{BlockData, Fields, Tag, chest, compound, layered};
use crate::machines::Furnace;
use crate::parts::{Coords, Hinge, Patch, Slopes, top_stairs};
use crate::rules::{self, BlueprintError, Pos, Settle, World};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DoorState {
    Closed,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Alignment {
    Free,
    Aligned,
}

pub struct Canvas {
    size: Pos,
    world: HashMap<Pos, Cell>,
    snow: Vec<String>,
    bare: Vec<([i32; 3], [i32; 3])>,
    block_data: HashMap<Pos, BlockData>,
    entities: Vec<TemplateEntity>,
    fault: Option<BlueprintError>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gable {
    pub ridge: Axis,
    pub span: [i32; 2],
    pub length: [i32; 2],
    pub y: i32,
    pub levels: i32,
}

impl Gable {
    pub const fn new(ridge: Axis, span: [i32; 2], length: [i32; 2], y: i32, levels: i32) -> Self {
        Gable {
            ridge,
            span,
            length,
            y,
            levels,
        }
    }
}

fn boxed(min: [i32; 3], max: [i32; 3]) -> impl Iterator<Item = Pos> {
    (min[0]..=max[0]).flat_map(move |x| {
        (min[1]..=max[1]).flat_map(move |y| (min[2]..=max[2]).map(move |z| (x, y, z)))
    })
}

impl Canvas {
    pub fn new(size: [i32; 3]) -> Self {
        let air = Cell::Exact(rules::block(Block::Air.location()));
        let [x, y, z] = size;
        Canvas {
            size: (x, y, z),
            world: boxed([0; 3], [x - 1, y - 1, z - 1])
                .map(|pos| (pos, air.clone()))
                .collect(),
            snow: Vec::new(),
            bare: Vec::new(),
            block_data: HashMap::new(),
            entities: Vec::new(),
            fault: None,
        }
    }

    pub fn size(&self) -> [i32; 3] {
        [self.size.0, self.size.1, self.size.2]
    }

    fn fail(&mut self, fault: BlueprintError) {
        self.fault.get_or_insert(fault);
    }

    fn put(&mut self, pos: Pos, cell: Cell) {
        if let Cell::Invalid(fault) = &cell {
            self.fail(fault.clone());
        }
        match self.world.get_mut(&pos) {
            Some(slot) => *slot = cell,
            None => self.fail(BlueprintError::Outside(pos)),
        }
    }

    pub fn place(&mut self, block: &Cell, x: i32, y: i32, z: i32) {
        self.put((x, y, z), block.clone());
    }

    pub fn solid(&mut self, block: &Cell, min: [i32; 3], max: [i32; 3]) {
        for pos in boxed(min, max) {
            self.put(pos, block.clone());
        }
    }

    pub fn void(&mut self, min: [i32; 3], max: [i32; 3]) {
        self.solid(&Cell::Void, min, max);
    }

    pub fn walls(&mut self, wall: &Cell, post: &Cell, min: [i32; 3], max: [i32; 3]) {
        for (x, y, z) in boxed(min, max) {
            match (x == min[0] || x == max[0], z == min[2] || z == max[2]) {
                (true, true) => self.put((x, y, z), post.clone()),
                (false, false) => {}
                _ => self.put((x, y, z), wall.clone()),
            }
        }
    }

    #[expect(
        clippy::excessive_nesting,
        reason = "lining test inline, rings laid from the outside in"
    )]
    pub fn hip_roof(
        &mut self,
        stairs: &str,
        lining: Option<&Cell>,
        min: [i32; 3],
        max: [i32; 2],
        levels: i32,
    ) {
        use Direction::{East, North, South, West};
        for i in 0..levels {
            let (a, b, c, d) = (min[0] + i, min[2] + i, max[0] - i, max[1] - i);
            if a > c || b > d || (a == c && b == d) {
                break;
            }
            for x in a..=c {
                for z in b..=d {
                    let facing = match (x == a, x == c, z == b, z == d) {
                        (true, _, true, _) => South,
                        (_, true, true, _) => West,
                        (_, true, _, true) => North,
                        (true, ..) => East,
                        (_, true, ..) => West,
                        (_, _, true, _) => South,
                        (_, _, _, true) => North,
                        _ => {
                            if let Some(lining) = lining
                                && (x == a + 1 || x == c - 1 || z == b + 1 || z == d - 1)
                            {
                                self.put((x, min[1] + i, z), lining.clone());
                            }
                            continue;
                        }
                    };
                    self.put((x, min[1] + i, z), cell::stairs(stairs, facing));
                }
            }
        }
    }

    pub fn stepped_gable(&mut self, gable: Gable, block: &Cell, top: Option<&Cell>) {
        let at = |u: i32, y: i32, r: i32| {
            if gable.ridge == Axis::Z {
                (u, y, r)
            } else {
                (r, y, u)
            }
        };
        for i in 0..gable.levels {
            let (a, b, y) = (gable.span[0] + i, gable.span[1] - i, gable.y + i);
            if a > b {
                break;
            }
            for r in gable.length[0]..=gable.length[1] {
                if a == b {
                    if let Some(top) = top {
                        self.put(at(a, y, r), top.clone());
                    }
                    continue;
                }
                self.put(at(a, y, r), block.clone());
                self.put(at(b, y, r), block.clone());
            }
        }
    }

    pub fn snow_on(&mut self, supports: &[&str]) {
        self.snow = supports.iter().map(|s| (*s).to_owned()).collect();
    }

    pub fn no_snow(&mut self, min: [i32; 3], max: [i32; 3]) {
        self.bare.push((min, max));
    }

    pub fn jigsaw(&mut self, at: [i32; 3], name: &str, pool: &str, final_state: &str) {
        self.jigsaw_data(at, name, pool, final_state, Alignment::Free);
    }

    pub fn jigsaw_aligned(&mut self, at: [i32; 3], name: &str, pool: &str, final_state: &str) {
        self.jigsaw_data(at, name, pool, final_state, Alignment::Aligned);
    }

    fn jigsaw_data(
        &mut self,
        at: [i32; 3],
        name: &str,
        pool: &str,
        final_state: &str,
        alignment: Alignment,
    ) {
        let data = BlockData::Jigsaw {
            name: name.to_owned(),
            pool: pool.to_owned(),
            final_state: final_state.to_owned(),
            aligned: alignment == Alignment::Aligned,
        };
        self.block_data.insert((at[0], at[1], at[2]), data);
    }

    pub fn chest(&mut self, at: [i32; 3], loot_table: &str) {
        self.block_data
            .insert((at[0], at[1], at[2]), chest(loot_table));
    }

    fn block_entity(&mut self, at: [i32; 3], data: Fields) {
        let data = BlockData::Fixed(compound(data));
        self.block_data.insert((at[0], at[1], at[2]), data);
    }

    pub fn entity(&mut self, pos: [f64; 3], block_pos: [i32; 3], nbt: &[Fields]) {
        self.entities.push(TemplateEntity {
            nbt: layered(nbt),
            block_pos,
            pos,
        });
    }

    pub fn void_air(&mut self, ys: RangeInclusive<i32>, kept: &[[i32; 3]]) {
        let air = Cell::Exact(rules::block(Block::Air.location()));
        for (&(x, y, z), cell) in &mut self.world {
            if ys.contains(&y) && *cell == air && !kept.contains(&[x, y, z]) {
                *cell = Cell::Void;
            }
        }
    }

    pub(crate) fn cells(&self) -> Result<BTreeMap<Pos, PaletteState>, BlueprintError> {
        if let Some(fault) = &self.fault {
            return Err(fault.clone());
        }
        let mut settled: HashSet<Pos> = HashSet::new();
        let mut world: World = HashMap::new();
        for (pos, cell) in &self.world {
            let state = match cell {
                Cell::Void => continue,
                Cell::Invalid(fault) => return Err(fault.clone()),
                Cell::Exact(state) => state.clone(),
                Cell::Settled(state) => {
                    settled.insert(*pos);
                    state.clone()
                }
                Cell::Ground => {
                    settled.insert(*pos);
                    rules::ground()
                }
            };
            world.insert(*pos, state);
        }

        let mut sources: Vec<(i32, Pos)> = world
            .iter()
            .filter_map(|(pos, state)| rules::partner(state, *pos).map(|(order, ..)| (order, *pos)))
            .collect();
        sources.sort_unstable();
        for (_, pos) in sources {
            if let Some((_, to, state)) =
                world.get(&pos).and_then(|state| rules::partner(state, pos))
            {
                world.insert(to, state);
                settled.remove(&to);
            }
        }
        if !self.snow.is_empty() {
            let bare: HashSet<Pos> = self
                .bare
                .iter()
                .flat_map(|(min, max)| boxed(*min, *max))
                .collect();
            for (pos, class) in rules::snow_supports(&world) {
                if self.snow.contains(&class) && !bare.contains(&pos) {
                    world.insert(pos, rules::thin_snow());
                    settled.remove(&pos);
                }
            }
        }

        let stripped: World = world
            .iter()
            .map(|(pos, state)| {
                let state = if settled.contains(pos) {
                    state.clone()
                } else {
                    rules::strip(state)
                };
                (*pos, state)
            })
            .collect();
        let mut settle = Settle::new(&stripped, self.size);
        Ok(world
            .into_iter()
            .map(|(pos, state)| {
                let state = if settled.contains(&pos) {
                    settle.full(pos).unwrap_or(state)
                } else {
                    state
                };
                (pos, state)
            })
            .collect())
    }

    pub fn template(&self) -> Result<Template, BlueprintError> {
        let mut palette: Vec<PaletteState> = Vec::new();
        let mut indices: HashMap<PaletteState, i32> = HashMap::new();
        let mut cells: Vec<(u8, Pos, PaletteState)> = self
            .cells()?
            .into_iter()
            .map(|(pos, state)| {
                let section = if self.block_data.contains_key(&pos) {
                    2
                } else if rules::is_full_block(&state) {
                    0
                } else {
                    1
                };
                (section, pos, state)
            })
            .collect();
        cells.sort_by_key(|&(section, (x, y, z), _)| (section, y, x, z));
        let blocks = cells
            .into_iter()
            .map(|(_, pos, state)| {
                let vertical = rules::property(&state, "orientation")
                    .is_some_and(|o| o.starts_with("up") || o.starts_with("down"));
                let next = palette.len() as i32;
                let index = *indices.entry(state).or_insert_with_key(|state| {
                    palette.push(state.clone());
                    next
                });
                TemplateBlock {
                    nbt: self.block_data.get(&pos).map(|data| data.to_nbt(vertical)),
                    pos: [pos.0, pos.1, pos.2],
                    state: index,
                }
            })
            .collect();
        let (x, y, z) = self.size;
        Ok(Template {
            size: [x, y, z],
            entities: self.entities.clone(),
            blocks,
            palette: Some(palette),
            palettes: None,
            data_version: VERSION.world_version,
        })
    }

    fn door_half(
        &mut self,
        door: &str,
        at: [i32; 3],
        facing: Direction,
        hinge: Hinge,
        state: DoorState,
    ) {
        let hinge = match hinge {
            Hinge::Left => "left",
            Hinge::Right => "right",
        };
        let lower = block(&format!(
            "{door}[facing={},half=lower,hinge={hinge},open={},powered=false]",
            facing.name(),
            state == DoorState::Open
        ));
        self.place(&lower, at[0], at[1], at[2]);
    }

    pub fn door(&mut self, door: &str, at: [i32; 3], facing: Direction, hinge: Hinge) {
        self.door_half(door, at, facing, hinge, DoorState::Closed);
    }

    pub fn open_door(&mut self, door: &str, at: [i32; 3], facing: Direction, hinge: Hinge) {
        self.door_half(door, at, facing, hinge, DoorState::Open);
    }

    pub fn bed(&mut self, bed: &str, foot: [i32; 3], facing: Direction) {
        let foot_part = block(&format!(
            "{bed}[facing={},occupied=false,part=foot]",
            facing.name()
        ));
        self.place(&foot_part, foot[0], foot[1], foot[2]);
    }

    pub fn window(&mut self, pane: &Cell, flank: Option<&Cell>, at: [i32; 3], along: Axis) {
        let [x, y, z] = at;
        self.place(pane, x, y, z);
        if let Some(flank) = flank {
            let (dx, dz) = if along == Axis::X { (1, 0) } else { (0, 1) };
            self.place(flank, x - dx, y, z - dz);
            self.place(flank, x + dx, y, z + dz);
        }
    }

    pub fn fill(&mut self, block: &Cell, xs: impl Coords, ys: impl Coords, zs: impl Coords) {
        let (ys, zs) = (ys.values(), zs.values());
        for x in xs.values() {
            for &y in &ys {
                for &z in &zs {
                    self.place(block, x, y, z);
                }
            }
        }
    }

    pub fn each(&mut self, block: &Cell, cells: &[[i32; 3]]) {
        for [x, y, z] in cells {
            self.place(block, *x, *y, *z);
        }
    }

    pub fn boxes(&mut self, block: &Cell, boxes: &[([i32; 3], [i32; 3])]) {
        for (min, max) in boxes {
            self.solid(block, *min, *max);
        }
    }

    pub fn posts(&mut self, post: &Cell, xs: &[i32], zs: &[i32], y: [i32; 2]) {
        for &x in xs {
            for &z in zs {
                self.solid(post, [x, y[0], z], [x, y[1], z]);
            }
        }
    }

    pub fn torch_post(&mut self, post: &Cell, at: [i32; 3], height: i32) {
        let [x, y, z] = at;
        self.solid(post, [x, y, z], [x, y + height - 1, z]);
        self.place(&block(Block::Torch.as_static_str()), x, y + height, z);
    }

    pub fn fence_ring(
        &mut self,
        fence: &Cell,
        gate: &Cell,
        min: [i32; 3],
        max: [i32; 2],
        gates: &[[i32; 2]],
    ) {
        self.walls(fence, fence, min, [max[0], min[1], max[1]]);
        for [x, z] in gates {
            self.place(gate, *x, min[1], *z);
        }
    }

    pub fn patch(&mut self, block: &Cell, y: i32, patch: &Patch) {
        let [width, _, depth] = self.size();
        for [x, z] in patch.cells() {
            if (0..width).contains(&x) && (0..depth).contains(&z) {
                self.place(block, x, y, z);
            }
        }
    }

    pub fn rows(&mut self, block: &Cell, y: i32, z: i32, extents: &[[i32; 2]]) {
        for (row, [from, to]) in extents.iter().enumerate() {
            let z = z + row as i32;
            self.solid(block, [*from, y, z], [*to, y, z]);
        }
    }

    pub fn runs(&mut self, block: &Cell, y: i32, runs: &[[i32; 3]]) {
        for [from, to, z] in runs {
            self.solid(block, [*from, y, *z], [*to, y, *z]);
        }
    }

    pub fn scatter(&mut self, block: &Cell, y: i32, cells: &[[i32; 2]]) {
        for [x, z] in cells {
            self.place(block, *x, y, *z);
        }
    }

    pub fn roof(&mut self, gable: Gable, stairs_block: &str, ridge: Option<&Cell>, slopes: Slopes) {
        let (low, high) = if gable.ridge == Axis::Z {
            (Direction::East, Direction::West)
        } else {
            (Direction::South, Direction::North)
        };
        let at = |u: i32, y: i32, r: i32| {
            if gable.ridge == Axis::Z {
                [u, y, r]
            } else {
                [r, y, u]
            }
        };
        let [first, last] = gable.length;
        let ends: Vec<i32> = [first, last]
            .into_iter()
            .zip(slopes.boards)
            .filter_map(|(end, boarded)| boarded.then_some(end))
            .collect();
        for i in 0..gable.levels {
            let (a, b, y) = (gable.span[0] + i, gable.span[1] - i, gable.y + i);
            if a >= b {
                break;
            }
            let sides = [
                (a, a + 1, low, high, slopes.low_from),
                (b, b - 1, high, low, slopes.high_from),
            ];
            for (row, under, facing, board, from) in sides {
                if i < from {
                    continue;
                }
                self.solid(
                    &stairs(stairs_block, facing),
                    at(row, y, first),
                    at(row, y, last),
                );
                if a + 2 < b {
                    for &end in &ends {
                        let [x, y, z] = at(under, y, end);
                        self.place(&top_stairs(stairs_block, board), x, y, z);
                    }
                }
            }
            if a + 2 == b
                && let Some(ridge) = ridge
            {
                self.solid(ridge, at(a + 1, y, first), at(a + 1, y, last));
            }
        }
    }

    pub fn socket(&mut self, at: [i32; 3], name: &str, pool: &str, final_state: &str) {
        self.place(&settled(Block::Jigsaw.as_static_str()), at[0], at[1], at[2]);
        self.jigsaw(at, name, pool, final_state);
    }

    pub fn socket_facing(
        &mut self,
        at: [i32; 3],
        orientation: &str,
        name: &str,
        pool: &str,
        final_state: &str,
    ) {
        let jigsaw = block(&format!("minecraft:jigsaw[orientation={orientation}]"));
        self.place(&jigsaw, at[0], at[1], at[2]);
        self.jigsaw(at, name, pool, final_state);
    }

    pub fn entrance(&mut self, at: [i32; 3], pool: &str, step: &str) {
        self.socket(at, "minecraft:building_entrance", pool, step);
    }

    pub fn spot(&mut self, at: [i32; 3], pool: &str, floor: &str) {
        self.socket_facing(at, "up_north", "minecraft:bottom", pool, floor);
    }

    pub fn dead_end(&mut self, at: [i32; 3]) {
        self.socket_facing(
            at,
            "east_up",
            "minecraft:street",
            "minecraft:empty",
            Block::StructureVoid.as_static_str(),
        );
    }

    pub fn jigsaw_layer(&mut self, y: i32) {
        let [width, _, depth] = self.size();
        self.void([0, y, 0], [width - 1, y, depth - 1]);
    }
}

#[rustfmt::skip]
const BARREL: Fields = &[("Items", Tag::List(&[])), ("id", Tag::String(BlockEntityType::Barrel.as_static_str()))];

#[rustfmt::skip]
const BELL: Fields = &[("id", Tag::String(BlockEntityType::Bell.as_static_str()))];

#[rustfmt::skip]
const BLAST_FURNACE: Fields = &[("lit_total_time", Tag::Short(0)), ("cooking_time_spent", Tag::Short(0)), ("Items", Tag::List(&[])), ("cooking_total_time", Tag::Short(0)), ("id", Tag::String(BlockEntityType::BlastFurnace.as_static_str())), ("lit_time_remaining", Tag::Short(0)), ("RecipesUsed", Tag::Compound(&[]))];

#[rustfmt::skip]
const BREWING_STAND: Fields = &[("Fuel", Tag::Byte(0)), ("Items", Tag::List(&[])), ("id", Tag::String(BlockEntityType::BrewingStand.as_static_str())), ("BrewTime", Tag::Short(0))];

#[rustfmt::skip]
const FURNACE: Fields = &[("lit_total_time", Tag::Short(0)), ("cooking_time_spent", Tag::Short(0)), ("Items", Tag::List(&[])), ("cooking_total_time", Tag::Short(0)), ("id", Tag::String(BlockEntityType::Furnace.as_static_str())), ("lit_time_remaining", Tag::Short(0)), ("RecipesUsed", Tag::Compound(&[]))];

#[rustfmt::skip]
const LECTERN: Fields = &[("id", Tag::String(BlockEntityType::Lectern.as_static_str()))];

#[rustfmt::skip]
const SMOKER: Fields = &[("lit_total_time", Tag::Short(0)), ("cooking_time_spent", Tag::Short(0)), ("Items", Tag::List(&[])), ("cooking_total_time", Tag::Short(0)), ("id", Tag::String(BlockEntityType::Smoker.as_static_str())), ("lit_time_remaining", Tag::Short(0)), ("RecipesUsed", Tag::Compound(&[]))];

impl Canvas {
    pub fn machine(&mut self, at: [i32; 3], state: &str, data: Fields) {
        self.place(&cell::block(state), at[0], at[1], at[2]);
        self.block_entity(at, data);
    }

    pub fn furnace(&mut self, at: [i32; 3], kind: Furnace, facing: Direction) {
        let (block, data) = match kind {
            Furnace::Furnace => (Block::Furnace, FURNACE),
            Furnace::BlastFurnace => (Block::BlastFurnace, BLAST_FURNACE),
            Furnace::Smoker => (Block::Smoker, SMOKER),
        };
        let state = format!(
            "{}[facing={},lit=false]",
            block.as_static_str(),
            facing.name()
        );
        self.machine(at, &state, data);
    }

    pub fn lectern(&mut self, at: [i32; 3], facing: Direction) {
        let facing = facing.name();
        let state = format!("minecraft:lectern[facing={facing},has_book=false,powered=false]");
        self.machine(at, &state, LECTERN);
    }

    pub fn brewing_stand(&mut self, at: [i32; 3]) {
        let state =
            "minecraft:brewing_stand[has_bottle_0=false,has_bottle_1=false,has_bottle_2=false]";
        self.machine(at, state, BREWING_STAND);
    }

    pub fn bell(&mut self, at: [i32; 3], attachment: &str, facing: Direction) {
        let facing = facing.name();
        let state =
            format!("minecraft:bell[attachment={attachment},facing={facing},powered=false]");
        self.machine(at, &state, BELL);
    }

    pub fn barrel(&mut self, at: [i32; 3], facing: Direction) {
        let state = format!("minecraft:barrel[facing={},open=false]", facing.name());
        self.machine(at, &state, BARREL);
    }
}

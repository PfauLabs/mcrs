use mcrs_minecraft_core::LightLevel;
use mcrs_voxel::SectionPos;

use crate::colors::{LightColors, LightType};
use crate::region::{REACH, SectionBricks};

const REGION_SIDE: u32 = SectionPos::SIZE as u32 + 2 * (REACH as u32 + 1);
pub const REGION_CELLS: usize = (REGION_SIDE * REGION_SIDE * REGION_SIDE) as usize;
pub const WAVES: usize = 15;
const MAX_LANES: usize = 64;
pub const SLOT_UNLOADED: u32 = u32::MAX;
pub const SLOT_ABOVE: u32 = u32::MAX - 1;

const LANE_WORDS: usize = 0;
const LANE_BASE: usize = 1;
const ATLAS: usize = 2;
const SLOTS: usize = ATLAS + 3;
const LANE_TABLE: usize = SLOTS + 27;
const COLOURS: usize = LANE_TABLE + 256 / 4;
pub const JOB_WORDS: usize = COLOURS + MAX_LANES;
const _: () = assert!(JOB_WORDS.is_multiple_of(4));

pub struct PackedBrick {
    pub words: Box<[u32]>,
    pub emitters: Vec<Emitter>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emitter {
    pub light_type: LightType,
    pub lights: u32,
}

const EVERY_NEIGHBOUR: u32 = (1 << 27) - 1;

fn lit_neighbours(local: usize, level: u8) -> u32 {
    let [x, z, y] =
        [local, local >> 4, local >> 8].map(|c| [(c & 15) as u8, 0, 15 - (c & 15) as u8]);
    let row = |spent: u8| {
        x.into_iter()
            .enumerate()
            .fold(0u32, |lit, (n, x)| lit | u32::from(x + spent < level) << n)
    };
    let plane = |spent: u8| row(spent + z[0]) | row(spent) << 3 | row(spent + z[2]) << 6;
    plane(y[0]) | plane(0) << 9 | plane(y[2]) << 18
}

pub fn pack(bricks: &SectionBricks) -> PackedBrick {
    let mut emitters: Vec<Emitter> = Vec::new();
    let words = bricks
        .entry
        .iter()
        .zip(&bricks.veto)
        .zip(&bricks.seeds)
        .enumerate()
        .map(|(local, ((&entry, &veto), &seed))| {
            let entry = entry.min(LightLevel::MAX.get());
            if seed.emission > 0 {
                match emitters
                    .iter_mut()
                    .find(|e| e.light_type == seed.light_type)
                {
                    Some(e) if e.lights == EVERY_NEIGHBOUR => {}
                    Some(e) => e.lights |= lit_neighbours(local, seed.emission),
                    None => emitters.push(Emitter {
                        light_type: seed.light_type,
                        lights: lit_neighbours(local, seed.emission),
                    }),
                }
            }
            u32::from(entry)
                | u32::from(veto) << 4
                | u32::from(seed.emission) << 8
                | u32::from(seed.light_type.0) << 16
        })
        .collect();
    emitters.sort_by_key(|e| e.light_type);
    PackedBrick { words, emitters }
}

pub fn neighbours(section: SectionPos) -> impl Iterator<Item = SectionPos> {
    (-1..=1).flat_map(move |dy| {
        (-1..=1).flat_map(move |dz| {
            (-1..=1).map(move |dx| SectionPos::new(section.x + dx, section.y + dy, section.z + dz))
        })
    })
}

pub fn reaching_types<'a>(
    section: SectionPos,
    emitters: impl Fn(SectionPos) -> Option<&'a [Emitter]>,
) -> Vec<LightType> {
    let mut types: Vec<LightType> = neighbours(section)
        .zip((0..27).rev())
        .flat_map(|(neighbour, towards_section)| {
            emitters(neighbour)
                .into_iter()
                .flatten()
                .filter(move |e| e.lights >> towards_section & 1 != 0)
                .map(|e| e.light_type)
        })
        .collect();
    types.sort_unstable();
    types.dedup();
    types
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub light_type: LightType,
    pub colour: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lanes(Box<[Lane]>);

impl Lanes {
    pub fn new(lanes: impl Into<Box<[Lane]>>) -> Option<Self> {
        let lanes = lanes.into();
        (lanes.len() <= MAX_LANES).then_some(Self(lanes))
    }

    pub fn of(types: &[LightType], colours: &LightColors) -> Option<Self> {
        let lanes: Box<[Lane]> = types
            .iter()
            .map(|&light_type| Lane {
                light_type,
                colour: colours.rgb(light_type),
            })
            .collect();
        Self::new(lanes)
    }

    pub fn as_slice(&self) -> &[Lane] {
        &self.0
    }
}

pub fn lane_words(lanes: usize) -> u32 {
    (lanes / 4 + usize::from(!lanes.is_multiple_of(4))) as u32
}

pub fn job_words(
    lanes: &Lanes,
    slots: [u32; 27],
    lane_base: u32,
    atlas_origin: [u32; 3],
) -> [u32; JOB_WORDS] {
    let lanes = lanes.as_slice();
    let mut words = [0u32; JOB_WORDS];
    words[LANE_WORDS] = lane_words(lanes.len());
    words[LANE_BASE] = lane_base;
    words[ATLAS..SLOTS].copy_from_slice(&atlas_origin);
    words[SLOTS..LANE_TABLE].copy_from_slice(&slots);
    let mut table = [0xffu8; 256];
    for (lane, l) in lanes.iter().enumerate() {
        if let Some(slot) = table.get_mut(l.light_type.0 as usize) {
            *slot = lane as u8;
        }
    }
    let (table, _) = table.as_chunks::<4>();
    for (word, bytes) in words[LANE_TABLE..COLOURS].iter_mut().zip(table) {
        *word = u32::from_le_bytes(*bytes);
    }
    for (word, lane) in words[COLOURS..].iter_mut().zip(lanes) {
        *word = lane.colour.map_or(0, |[r, g, b]| {
            u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16 | 1 << 24
        });
    }
    words
}

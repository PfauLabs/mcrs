use glam::DVec3;

use crate::bench::adapter::PlayerMode;

pub(crate) const FLOOR_Y: i32 = -60;
const FORCELOAD_SIDE_CHUNKS: i32 = 16;
const FORCELOAD_MARGIN: i32 = 16;
pub(crate) const SAMPLE_PREFIX: &str = "mbs";
pub(crate) const WATCHER_NAME: &str = "mobbench";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ai {
    On,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Area {
    pub min_x: i32,
    pub min_z: i32,
    pub size: i32,
}

impl Area {
    #[must_use]
    pub(crate) fn center(self) -> DVec3 {
        DVec3::new(
            f64::from(self.min_x) + f64::from(self.size) / 2.0,
            f64::from(FLOOR_Y),
            f64::from(self.min_z) + f64::from(self.size) / 2.0,
        )
    }
}

pub(crate) const PEN: Area = Area {
    min_x: -125,
    min_z: -125,
    size: 250,
};

pub(crate) const ROAM: Area = Area {
    min_x: 380,
    min_z: -320,
    size: 640,
};

pub(crate) const PEN_WATCH: DVec3 = DVec3::new(-130.5, -58.0, 0.5);

#[must_use]
pub(crate) fn settings() -> Vec<String> {
    [
        "gamerule spawn_mobs false",
        "gamerule spawn_monsters false",
        "gamerule spawn_patrols false",
        "gamerule spawn_wandering_traders false",
        "gamerule advance_time false",
        "gamerule advance_weather false",
        "gamerule max_entity_cramming 0",
        "gamerule mob_drops false",
        "time set noon",
        "weather clear",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[must_use]
pub(crate) fn forceload(area: Area) -> Vec<String> {
    let low = |min: i32| (min - FORCELOAD_MARGIN) >> 4;
    let high = |min: i32| (min + area.size - 1 + FORCELOAD_MARGIN) >> 4;
    let mut lines = Vec::new();
    let mut chunk_x = low(area.min_x);
    while chunk_x <= high(area.min_x) {
        let end_x = (chunk_x + FORCELOAD_SIDE_CHUNKS - 1).min(high(area.min_x));
        let mut chunk_z = low(area.min_z);
        while chunk_z <= high(area.min_z) {
            let end_z = (chunk_z + FORCELOAD_SIDE_CHUNKS - 1).min(high(area.min_z));
            lines.push(format!(
                "forceload add {} {} {} {}",
                chunk_x * 16,
                chunk_z * 16,
                end_x * 16 + 15,
                end_z * 16 + 15
            ));
            chunk_z = end_z + 1;
        }
        chunk_x = end_x + 1;
    }
    lines
}

#[must_use]
pub(crate) fn fence(area: Area) -> Vec<String> {
    let (low_x, low_z) = (area.min_x - 1, area.min_z - 1);
    let (high_x, high_z) = (area.min_x + area.size, area.min_z + area.size);
    let y = FLOOR_Y;
    [
        (low_x, low_z, high_x, low_z),
        (low_x, high_z, high_x, high_z),
        (low_x, low_z, low_x, high_z),
        (high_x, low_z, high_x, high_z),
    ]
    .map(|(x1, z1, x2, z2)| format!("fill {x1} {y} {z1} {x2} {y} {z2} minecraft:oak_fence"))
    .to_vec()
}

const UUID_HIGH: u32 = 0x006d_6273;
const STIR_STEP: usize = 7919;

#[must_use]
pub(crate) fn pig_uuid(generation: u32, index: usize) -> String {
    format!(
        "{UUID_HIGH:08x}-{:04x}-{:04x}-0000-0000{:08x}",
        generation >> 16,
        generation & 0xffff,
        index as u32
    )
}

#[must_use]
pub(crate) fn sample_index(count: usize, samples: usize, sample: usize) -> usize {
    let stride = count
        .checked_div(samples)
        .map_or(usize::MAX, |stride| stride.max(1));
    sample * stride + stride / 2
}

#[must_use]
pub(crate) fn summons(
    area: Area,
    generation: u32,
    count: usize,
    samples: usize,
    ai: Ai,
) -> Vec<String> {
    let side = (count as f64).sqrt().ceil().max(1.0) as usize;
    let spacing = f64::from(area.size) / side as f64;
    let named: Vec<usize> = (0..samples)
        .map(|sample| sample_index(count, samples, sample))
        .collect();
    (0..count)
        .map(|index| {
            let x = f64::from(area.min_x) + ((index % side) as f64 + 0.5) * spacing;
            let z = f64::from(area.min_z) + ((index / side) as f64 + 0.5) * spacing;
            let no_ai = match ai {
                Ai::On => "",
                Ai::Off => ",NoAI:1b",
            };
            let uuid = format!(
                "UUID:[I;{UUID_HIGH},{},0,{}]{no_ai}",
                generation as i32,
                index as u32 as i32
            );
            match named.iter().position(|named| *named == index) {
                Some(sample) => format!(
                    "summon minecraft:pig {x:.2} {FLOOR_Y} {z:.2} {{{uuid},CustomName:\"{SAMPLE_PREFIX}{sample}\"}}"
                ),
                None => format!("summon minecraft:pig {x:.2} {FLOOR_Y} {z:.2} {{{uuid}}}"),
            }
        })
        .collect()
}

pub(crate) const KILL_PIGS: &str = "kill @e[type=minecraft:pig]";
pub(crate) const COUNT_PIGS: &str = "execute if entity @e[type=minecraft:pig]";
pub(crate) const COUNT_SPECTATORS: &str = "execute if entity @a[gamemode=spectator]";

#[must_use]
pub(crate) fn panic_hits(generation: u32, round: usize, hit: usize, count: usize) -> Vec<String> {
    (0..hit.min(count))
        .map(|offset| {
            let index = ((round * hit + offset) * STIR_STEP) % count.max(1);
            format!("damage {} 0 minecraft:cactus", pig_uuid(generation, index))
        })
        .collect()
}

#[must_use]
pub(crate) fn sample_query(generation: u32, count: usize, samples: usize, sample: usize) -> String {
    format!(
        "data get entity {} Pos",
        pig_uuid(generation, sample_index(count, samples, sample))
    )
}

#[must_use]
pub(crate) fn game_mode(player: &str, mode: PlayerMode) -> String {
    format!("gamemode {} {player}", mode.as_str())
}

#[must_use]
pub(crate) fn teleport(player: &str, at: DVec3) -> String {
    format!("tp {player} {} {} {}", at.x, at.y, at.z)
}

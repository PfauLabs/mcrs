use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume};

use crate::multiface_growth::{MultifaceStates, face_bit, spread_positions};
use mcrs_minecraft_worldgen_tree_place::trunk::all_shuffled;
use mcrs_voxel::BlockPos;

const GROWTH_SPAWN_COST: i32 = 50;
const NO_GROWTH_RADIUS: i32 = 1;
const CHARGE_DECAY_RATE: i32 = 5;
const ADDITIONAL_DECAY_RATE: i32 = 10;
const MAX_GROWTH_RATE_RADIUS: i32 = 24;
const MAX_CURSORS: usize = 32;
const MAX_CHARGE: i32 = 1000;
const MAX_CURSOR_DISTANCE: i32 = 1024;
const SHRIEKER_PLACEMENT_RATE: i32 = 11;
const GROWTH_INHIBITOR_RANGE: i32 = 4;
const MAX_WORLDGEN_SPREAD_SQ: i32 = 144;

#[derive(Clone, Debug)]
pub struct CompiledSculkPatch {
    pub charge_count: i32,
    pub amount_per_charge: i32,
    pub spread_attempts: i32,
    pub growth_rounds: i32,
    pub spread_rounds: i32,
    pub vein: MultifaceStates,
    pub sculk: VoxelId,
    pub sculk_states: StateMask,
    pub blocks_vein: StateMask,
    pub fire: StateMask,
    pub replaceable_world_gen: StateMask,
    pub substrate: StateMask,
    pub growth_inhibitors: StateMask,
    pub sensor: [VoxelId; 2],
    pub shrieker: [VoxelId; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    Default,
    Sculk,
    Vein,
}

const DEFAULT_SPREAD_ORDER: usize = 3;
const SAME_SPACE_ORDER: usize = 1;

struct Cursor {
    pos: BlockPos,
    charge: i32,
    update_delay: i32,
    decay_delay: i32,
    facings: Option<u8>,
}

impl CompiledSculkPatch {
    fn vein_state(&self, faces: u8, waterlogged: bool) -> Option<VoxelId> {
        self.vein.state_with(faces, waterlogged)
    }

    fn behaviour(&self, state: VoxelId) -> Behaviour {
        if self.vein.faces_of(state).is_some() {
            Behaviour::Vein
        } else if self.sculk_states.contains(state.0 as usize) {
            Behaviour::Sculk
        } else {
            Behaviour::Default
        }
    }
}

pub fn place_sculk_patch<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool {
    if !can_spread_from(config, site, origin) {
        return false;
    }
    let mut cursors: Vec<Cursor> = Vec::new();
    for round in 0..config.spread_rounds + config.growth_rounds {
        for _ in 0..config.charge_count {
            add_cursors(&mut cursors, origin, config.amount_per_charge);
        }
        let spread_veins = round < config.spread_rounds;
        for _ in 0..config.spread_attempts {
            update_cursors(config, site, &mut cursors, origin, spread_veins);
        }
        cursors.clear();
    }
    true
}

fn can_spread_from<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool {
    let state = site.get(origin);
    if config.behaviour(state) != Behaviour::Default {
        return true;
    }
    if !site.states.air_states.contains(state.0 as usize) && state != site.states.water {
        return false;
    }
    Direction::ALL.into_iter().any(|direction| {
        let neighbour = site.get(origin + direction.normal());
        site.states.sturdy_up.contains(neighbour.0 as usize)
    })
}

fn add_cursors(cursors: &mut Vec<Cursor>, pos: BlockPos, mut charge: i32) {
    while charge > 0 {
        let current = charge.min(MAX_CHARGE);
        if cursors.len() < MAX_CURSORS {
            cursors.push(Cursor {
                pos,
                charge: current,
                update_delay: 0,
                decay_delay: 1,
                facings: None,
            });
        }
        charge -= current;
    }
}

fn update_cursors<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    cursors: &mut Vec<Cursor>,
    origin: BlockPos,
    spread_veins: bool,
) {
    cursors.retain_mut(|cursor| {
        if (cursor.pos - origin).abs().max_element() > MAX_CURSOR_DISTANCE {
            return false;
        }
        update_cursor(config, site, cursor, origin, spread_veins);
        cursor.charge > 0
    });
}

fn update_cursor<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    cursor: &mut Cursor,
    origin: BlockPos,
    spread_veins: bool,
) {
    if cursor.charge <= 0 {
        return;
    }
    if cursor.update_delay > 0 {
        cursor.update_delay -= 1;
        return;
    }

    let mut current = site.get(cursor.pos);
    let mut behaviour = config.behaviour(current);
    if spread_veins
        && attempt_spread_vein(config, site, cursor.pos, current, behaviour, cursor.facings)
        && behaviour != Behaviour::Sculk
    {
        current = site.get(cursor.pos);
        behaviour = config.behaviour(current);
    }

    cursor.charge = attempt_use_charge(config, site, cursor, behaviour, origin, spread_veins);
    if cursor.charge <= 0 {
        on_discharged(config, site, current, cursor.pos);
        return;
    }

    let Some(next) = valid_movement_pos(config, site, cursor.pos, origin) else {
        on_discharged(config, site, current, cursor.pos);
        cursor.charge = 0;
        return;
    };
    on_discharged(config, site, current, cursor.pos);
    cursor.pos = next;
    current = site.get(next);

    match config.behaviour(current) {
        Behaviour::Default => {}
        Behaviour::Sculk => cursor.facings = Some(0),
        Behaviour::Vein => {
            cursor.facings = config.vein.faces_of(current).map(|(faces, _)| faces);
        }
    }
    cursor.decay_delay = match behaviour {
        Behaviour::Default => (cursor.decay_delay - 1).max(0),
        _ => 1,
    };
    cursor.update_delay = 1;
}

fn attempt_spread_vein<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    state: VoxelId,
    behaviour: Behaviour,
    facings: Option<u8>,
) -> bool {
    match behaviour {
        Behaviour::Sculk | Behaviour::Vein => {
            spread_all(config, site, state, pos, DEFAULT_SPREAD_ORDER)
        }
        Behaviour::Default => match facings {
            None => spread_all(config, site, state, pos, SAME_SPACE_ORDER),
            Some(0) => spread_all(config, site, state, pos, DEFAULT_SPREAD_ORDER),
            Some(faces) => {
                (site.states.air_states.contains(state.0 as usize)
                    || site.states.water_source.contains(state.0 as usize))
                    && regrow(config, site, pos, state, faces)
            }
        },
    }
}

fn regrow<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    existing: VoxelId,
    faces: u8,
) -> bool {
    let mut grown = 0u8;
    for direction in Direction::ALL {
        if faces & face_bit(direction) != 0 && {
            let neighbour = site.get(pos + direction.normal());
            site.states.sturdy_up.contains(neighbour.0 as usize)
        } {
            grown |= face_bit(direction);
        }
    }
    if grown == 0 {
        return false;
    }
    let waterlogged = site.states.any_fluid.contains(existing.0 as usize);
    let Some(vein) = config.vein_state(grown, waterlogged) else {
        return false;
    };
    site.set(pos, vein);
    true
}

fn spread_all<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    source: VoxelId,
    pos: BlockPos,
    spreads: usize,
) -> bool {
    let source_faces = config.vein.faces_of(source).map(|(faces, _)| faces);
    let mut placed = false;
    for from_face in Direction::ALL {
        if source_faces.is_some_and(|faces| faces & face_bit(from_face) == 0) {
            continue;
        }
        for spread in Direction::ALL {
            placed |= spread_toward(config, site, source_faces, pos, from_face, spread, spreads);
        }
    }
    placed
}

fn spread_toward<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    source_faces: Option<u8>,
    pos: BlockPos,
    from_face: Direction,
    spread: Direction,
    spreads: usize,
) -> bool {
    if spread.axis() == from_face.axis() {
        return false;
    }
    if source_faces
        .is_some_and(|faces| faces & face_bit(from_face) == 0 || faces & face_bit(spread) != 0)
    {
        return false;
    }
    for (target, face) in spread_positions(pos, spread, from_face)
        .into_iter()
        .take(spreads)
    {
        if !can_spread_into(config, site, pos, target, face) {
            continue;
        }
        let old = site.get(target);
        let Some(state) = config.vein.state_for_placement(site, old, target, face) else {
            return false;
        };
        site.set(target, state);
        return true;
    }
    false
}

fn can_spread_into<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    source: BlockPos,
    target: BlockPos,
    face: Direction,
) -> bool {
    if site.holds(&config.blocks_vein, target + face.normal()) {
        return false;
    }
    if (source.as_ivec3() - target.as_ivec3()).abs().element_sum() == 2 && {
        let behind = site.get(source + face.opposite().normal());
        site.states.sturdy_up.contains(behind.0 as usize)
    } {
        return false;
    }
    let existing = site.get(target);
    if site.states.any_fluid.contains(existing.0 as usize)
        && !site.states.water_source.contains(existing.0 as usize)
    {
        return false;
    }
    if config.fire.contains(existing.0 as usize) {
        return false;
    }
    let replaceable = site.states.replaceable.contains(existing.0 as usize)
        || site.states.air_states.contains(existing.0 as usize)
        || config.vein.faces_of(existing).is_some()
        || existing == site.states.water;
    replaceable
        && config
            .vein
            .state_for_placement(site, existing, target, face)
            .is_some()
}

fn attempt_use_charge<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    cursor: &Cursor,
    behaviour: Behaviour,
    origin: BlockPos,
    spread_veins: bool,
) -> i32 {
    match behaviour {
        Behaviour::Default => {
            if cursor.decay_delay > 0 {
                cursor.charge
            } else {
                0
            }
        }
        Behaviour::Vein => {
            if spread_veins && attempt_place_sculk(config, site, cursor.pos) {
                cursor.charge - 1
            } else if site.rng.next_i32_bound(CHARGE_DECAY_RATE) == 0 {
                (cursor.charge as f32 * 0.5).floor() as i32
            } else {
                cursor.charge
            }
        }
        Behaviour::Sculk => sculk_use_charge(config, site, cursor, origin),
    }
}

fn attempt_place_sculk<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> bool {
    let state = site.get(pos);
    let Some((faces, _)) = config.vein.faces_of(state) else {
        return false;
    };
    for support in all_shuffled(site.rng) {
        if faces & face_bit(support) == 0 {
            continue;
        }
        let support_pos = pos + support.normal();
        if !site.holds(&config.replaceable_world_gen, support_pos) {
            continue;
        }
        site.set(support_pos, config.sculk);
        spread_all(
            config,
            site,
            config.sculk,
            support_pos,
            DEFAULT_SPREAD_ORDER,
        );
        let skip = support.opposite();
        for direction in Direction::ALL {
            if direction == skip {
                continue;
            }
            let vein_pos = support_pos + direction.normal();
            let vein_state = site.get(vein_pos);
            if config.vein.faces_of(vein_state).is_some() {
                on_discharged(config, site, vein_state, vein_pos);
            }
        }
        return true;
    }
    false
}

fn sculk_use_charge<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    cursor: &Cursor,
    origin: BlockPos,
) -> i32 {
    let charge = cursor.charge;
    if charge == 0 || site.rng.next_i32_bound(CHARGE_DECAY_RATE) != 0 {
        return charge;
    }
    let distance = (cursor.pos - origin).as_dvec3().length_squared();
    let close = distance < f64::from(NO_GROWTH_RADIUS * NO_GROWTH_RADIUS);
    if !close && can_place_growth(config, site, cursor.pos) {
        if site.rng.next_i32_bound(GROWTH_SPAWN_COST) < charge {
            let growth = cursor.pos + IVec3::Y;
            let state = random_growth_state(config, site, growth);
            site.set(growth, state);
        }
        return (charge - GROWTH_SPAWN_COST).max(0);
    }
    if site.rng.next_i32_bound(ADDITIONAL_DECAY_RATE) != 0 {
        return charge;
    }
    charge
        - if close {
            1
        } else {
            decay_penalty(distance, charge)
        }
}

fn decay_penalty(distance_sq: f64, charge: i32) -> i32 {
    let outer = ((distance_sq.sqrt() as f32) - NO_GROWTH_RADIUS as f32).powi(2);
    let max_reach = ((MAX_GROWTH_RATE_RADIUS - NO_GROWTH_RADIUS).pow(2)) as f32;
    let factor = (outer / max_reach).min(1.0);
    ((charge as f32 * factor * 0.5) as i32).max(1)
}

fn random_growth_state<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> VoxelId {
    let family = if site.rng.next_i32_bound(SHRIEKER_PLACEMENT_RATE) == 0 {
        &config.shrieker
    } else {
        &config.sensor
    };
    let [dry, wet] = *family;
    let state = site.get(pos);
    if site.states.any_fluid.contains(state.0 as usize) {
        wet
    } else {
        dry
    }
}

fn can_place_growth<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    pos: BlockPos,
) -> bool {
    let above = site.get(pos + IVec3::Y);
    if !site.states.air_states.contains(above.0 as usize) && above != site.states.water {
        return false;
    }
    let mut found = 0;
    for z in pos.z - GROWTH_INHIBITOR_RANGE..=pos.z + GROWTH_INHIBITOR_RANGE {
        for y in pos.y..=pos.y + 2 {
            for x in pos.x - GROWTH_INHIBITOR_RANGE..=pos.x + GROWTH_INHIBITOR_RANGE {
                if site.holds(&config.growth_inhibitors, BlockPos::new(x, y, z)) {
                    found += 1;
                    if found > 2 {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn on_discharged<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    state: VoxelId,
    pos: BlockPos,
) {
    let Some((mut faces, waterlogged)) = config.vein.faces_of(state) else {
        return;
    };
    for direction in Direction::ALL {
        if faces & face_bit(direction) != 0
            && site.holds(&config.sculk_states, pos + direction.normal())
        {
            faces &= !face_bit(direction);
        }
    }
    let next = if faces == 0 {
        if waterlogged {
            site.states.water
        } else {
            site.states.air
        }
    } else {
        let Some(vein) = config.vein_state(faces, waterlogged) else {
            return;
        };
        vein
    };
    site.set(pos, next);
}

const NON_CORNER_NEIGHBOURS: [IVec3; 18] = [
    IVec3::new(0, -1, -1),
    IVec3::new(-1, 0, -1),
    IVec3::new(0, 0, -1),
    IVec3::new(1, 0, -1),
    IVec3::new(0, 1, -1),
    IVec3::new(-1, -1, 0),
    IVec3::new(0, -1, 0),
    IVec3::new(1, -1, 0),
    IVec3::new(-1, 0, 0),
    IVec3::new(1, 0, 0),
    IVec3::new(-1, 1, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(1, 1, 0),
    IVec3::new(0, -1, 1),
    IVec3::new(-1, 0, 1),
    IVec3::new(0, 0, 1),
    IVec3::new(1, 0, 1),
    IVec3::new(0, 1, 1),
];

fn shuffled_neighbours(rng: &mut WorldgenRandom) -> [IVec3; 18] {
    let mut offsets = NON_CORNER_NEIGHBOURS;
    mcrs_minecraft_random::shuffle(&mut offsets, rng);
    offsets
}

fn valid_movement_pos<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    origin: BlockPos,
) -> Option<BlockPos> {
    let mut found = pos;
    for offset in shuffled_neighbours(site.rng) {
        let neighbour = pos + offset;
        let dx = origin.x - neighbour.x;
        let dz = origin.z - neighbour.z;
        if dx * dx + dz * dz > MAX_WORLDGEN_SPREAD_SQ {
            continue;
        }
        let transferee = site.get(neighbour);
        if config.behaviour(transferee) == Behaviour::Default
            || !movement_unobstructed(site, pos, neighbour)
        {
            continue;
        }
        found = neighbour;
        if has_substrate_access(config, site, transferee, neighbour) {
            break;
        }
    }
    (found != pos).then_some(found)
}

fn has_substrate_access<W: WorldGenVolume>(
    config: &CompiledSculkPatch,
    site: &mut Site<'_, W>,
    state: VoxelId,
    pos: BlockPos,
) -> bool {
    let Some((faces, _)) = config.vein.faces_of(state) else {
        return false;
    };
    Direction::ALL.into_iter().any(|direction| {
        faces & face_bit(direction) != 0 && site.holds(&config.substrate, pos + direction.normal())
    })
}

fn movement_unobstructed<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    from: BlockPos,
    to: BlockPos,
) -> bool {
    if (from.as_ivec3() - to.as_ivec3()).abs().element_sum() == 1 {
        return true;
    }
    let delta = to - from;
    [IVec3::X, IVec3::Y, IVec3::Z]
        .into_iter()
        .map(|axis| axis * delta)
        .filter(|step| *step != IVec3::ZERO)
        .any(|step| {
            let state = site.get(from + step);
            !site.states.sturdy_up.contains(state.0 as usize)
        })
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};
    use rustc_hash::FxHashMap as HashMap;

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_feature::placer::BoxRegion;
    use mcrs_minecraft_worldgen_fixtures::AIR;

    const STONE: VoxelId = VoxelId(1);
    const SCULK: VoxelId = VoxelId(2);
    const VEIN_BASE: u16 = 100;
    const AT: BlockPos = BlockPos::new(0, 60, 0);

    fn vein_table() -> MultifaceStates {
        let mut by_faces = [[VoxelId(0); 64]; 2];
        let mut of_state = HashMap::default();
        for waterlogged in 0..2u16 {
            for faces in 0..64u16 {
                let id = VEIN_BASE + waterlogged * 64 + faces;
                by_faces[waterlogged as usize][faces as usize] = VoxelId(id);
                of_state.insert(id, (faces as u8, waterlogged == 1));
            }
        }
        MultifaceStates { by_faces, of_state }
    }

    fn config() -> CompiledSculkPatch {
        CompiledSculkPatch {
            charge_count: 1,
            amount_per_charge: 32,
            spread_attempts: 8,
            growth_rounds: 0,
            spread_rounds: 1,
            vein: vein_table(),
            sculk: SCULK,
            sculk_states: mask_of([SCULK]),
            blocks_vein: mask_of([SCULK]),
            fire: StateMask::default(),
            replaceable_world_gen: mask_of([STONE]),
            substrate: mask_of([STONE]),
            growth_inhibitors: StateMask::default(),
            sensor: [VoxelId(20), VoxelId(21)],
            shrieker: [VoxelId(22), VoxelId(23)],
        }
    }

    fn cave(mut volume: BoxRegion) -> BoxRegion {
        volume.world.water = VoxelId(9);
        volume.world.replaceable = mask_of([AIR]);
        volume.world.sturdy_up = mask_of([STONE, SCULK]);
        volume
    }

    fn floor() -> BoxRegion {
        cave(BoxRegion::arena_with(
            (-6..=6)
                .flat_map(|x| (-6..=6).map(move |z| ((x, AT.y - 1, z), STONE)))
                .collect::<Vec<_>>(),
        ))
    }

    fn place(
        config: &CompiledSculkPatch,
        volume: &mut BoxRegion,
        rng: &mut WorldgenRandom,
        at: BlockPos,
    ) -> bool {
        let world = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut site = Site {
            volume,
            states: &world,
            denied: &mut denied,
            rng,
        };
        place_sculk_patch(config, &mut site, at)
    }

    #[test]
    fn a_patch_with_no_support_places_nothing_and_draws_nothing() {
        let mut volume = cave(BoxRegion::arena());
        let mut rng = WorldgenRandom::new(7);
        let before = rng.clone();

        assert!(!place(&config(), &mut volume, &mut rng, AT));
        assert_eq!(rng, before);
        assert!(volume.written().is_empty());
    }

    #[test]
    fn a_patch_over_a_floor_veins_the_origin_and_sculks_what_it_hangs_on() {
        let config = config();
        let mut volume = floor();
        let mut rng = WorldgenRandom::new(7);

        assert!(place(&config, &mut volume, &mut rng, AT));

        let (down_face, _) = (config.vein.faces_of(volume.written()[0].1)).expect("a vein first");
        assert_eq!(down_face, face_bit(Direction::Down));
        assert_eq!(volume.written()[0].0, (AT.x, AT.y, AT.z));
        assert!(
            volume.written().iter().any(|(_, state)| *state == SCULK),
            "no sculk grew under the patch"
        );
    }
}

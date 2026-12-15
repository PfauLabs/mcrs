use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume};
use mcrs_minecraft_worldgen_template_place::reorient;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::GeneratedBlockEntity;

#[derive(Clone, Debug)]
pub struct CompiledMonsterRoom {
    pub cobblestone: VoxelId,
    pub mossy_cobblestone: VoxelId,
    pub spawner: VoxelId,
    pub chest_facing: [VoxelId; 4],
    pub chest_states: StateMask,
    pub spawner_states: StateMask,
    pub cannot_replace: StateMask,
}

const MOBS: [mcrs_minecraft_entity_type_key::entity_type_keys::EntityType; 4] = [
    mcrs_minecraft_entity_type_key::entity_type_keys::EntityType::Skeleton,
    mcrs_minecraft_entity_type_key::entity_type_keys::EntityType::Zombie,
    mcrs_minecraft_entity_type_key::entity_type_keys::EntityType::Zombie,
    mcrs_minecraft_entity_type_key::entity_type_keys::EntityType::Spider,
];

#[derive(Clone, Debug)]
pub struct CompiledBonusChest {
    pub chest: VoxelId,
    pub torch: VoxelId,
}
pub fn place_monster_room<W: WorldGenVolume>(
    config: &CompiledMonsterRoom,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool {
    let x_radius = site.rng.next_i32_bound(2) + 2;
    let (min_x, max_x) = (-x_radius - 1, x_radius + 1);
    let z_radius = site.rng.next_i32_bound(2) + 2;
    let (min_z, max_z) = (-z_radius - 1, z_radius + 1);

    let mut holes = 0;
    for dx in min_x..=max_x {
        for dy in -1..=4 {
            for dz in min_z..=max_z {
                let pos = origin + IVec3::new(dx, dy, dz);
                let solid = site.holds(&site.states.solid, pos);
                if (dy == -1 || dy == 4) && !solid {
                    return false;
                }
                if (dx == min_x || dx == max_x || dz == min_z || dz == max_z)
                    && dy == 0
                    && site.is_air(pos)
                    && site.is_air(pos + IVec3::Y)
                {
                    holes += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&holes) {
        return false;
    }

    let min_y = site.volume.extent().min_y;
    for dx in min_x..=max_x {
        for dy in (-1..=3).rev() {
            for dz in min_z..=max_z {
                let pos = origin + IVec3::new(dx, dy, dz);
                let state = site.get(pos);
                if dx == min_x || dy == -1 || dz == min_z || dx == max_x || dy == 4 || dz == max_z {
                    place_room_wall(config, site, pos, state, dy, min_y);
                } else if !config.chest_states.contains(state.0 as usize)
                    && !config.spawner_states.contains(state.0 as usize)
                {
                    site.set_unless(&config.cannot_replace, pos, site.states.cave_air);
                }
            }
        }
    }

    for _ in 0..2 {
        for _ in 0..3 {
            let pos = BlockPos::new(
                origin.x + site.rng.next_i32_bound(x_radius * 2 + 1) - x_radius,
                origin.y,
                origin.z + site.rng.next_i32_bound(z_radius * 2 + 1) - z_radius,
            );
            if !site.is_air(pos) {
                continue;
            }
            let walls = Direction::HORIZONTAL
                .iter()
                .filter(|side| site.holds(&site.states.solid, pos + side.normal()))
                .count();
            if walls != 1 {
                continue;
            }
            let chest = reorient(&config.chest_facing, &config.chest_states, site, pos);
            if site.set_unless(&config.cannot_replace, pos, chest) {
                let loot_seed = site.rng.next_java_long();
                site.add_block_entity(GeneratedBlockEntity::chest(
                    pos,
                    mcrs_minecraft_loot::loot_table_keys::CHESTS_SIMPLE_DUNGEON.to_string(),
                    loot_seed,
                ));
            }
            break;
        }
    }

    let placed = site.set_unless(&config.cannot_replace, origin, config.spawner);
    if (placed || site.holds(&config.spawner_states, origin))
        && let Some(mob) = MOBS.get(site.rng.next_i32_bound(4) as usize)
    {
        site.add_block_entity(GeneratedBlockEntity::mob_spawner(
            origin,
            mob.as_static_str(),
        ));
    }
    true
}

fn shuffled_range(rng: &mut WorldgenRandom, min: i32, max: i32) -> Vec<i32> {
    let mut values: Vec<i32> = (min..=max).collect();
    mcrs_minecraft_random::shuffle(&mut values, rng);
    values
}

pub fn place_bonus_chest<W: WorldGenVolume>(
    config: &CompiledBonusChest,
    site: &mut Site<'_, W>,
    origin: BlockPos,
) -> bool {
    let min_x = (origin.x >> 4) << 4;
    let min_z = (origin.z >> 4) << 4;
    let xs = shuffled_range(site.rng, min_x, min_x + 15);
    let zs = shuffled_range(site.rng, min_z, min_z + 15);

    for x in xs {
        for &z in &zs {
            let y = site.height(HeightmapName::MotionBlockingNoLeaves, x, z);
            let pos = BlockPos::new(x, y, z);
            let state = site.get(pos);
            if !site.states.air_states.contains(state.0 as usize)
                && !site.states.empty_collision.contains(state.0 as usize)
            {
                continue;
            }
            site.set(pos, config.chest);
            let loot_seed = site.rng.next_java_long();
            site.add_block_entity(GeneratedBlockEntity::chest(
                pos,
                mcrs_minecraft_loot::loot_table_keys::CHESTS_SPAWN_BONUS_CHEST.to_string(),
                loot_seed,
            ));
            for side in Direction::HORIZONTAL {
                let torch = pos + side.normal();
                if site.holds(&site.states.sturdy_up, torch + IVec3::NEG_Y) {
                    site.set(torch, config.torch);
                }
            }
            return true;
        }
    }
    false
}

fn place_room_wall<W: WorldGenVolume>(
    config: &CompiledMonsterRoom,
    site: &mut Site<'_, W>,
    pos: BlockPos,
    state: VoxelId,
    dy: i32,
    min_y: i32,
) {
    let floor_missing = pos.y >= min_y && {
        let below = site.get(pos + IVec3::NEG_Y);
        !site.states.solid.contains(below.0 as usize)
    };
    if floor_missing {
        site.set(pos, site.states.cave_air);
    } else if site.states.solid.contains(state.0 as usize)
        && !config.chest_states.contains(state.0 as usize)
    {
        let state = if dy == -1 && site.rng.next_i32_bound(4) != 0 {
            config.mossy_cobblestone
        } else {
            config.cobblestone
        };
        site.set_unless(&config.cannot_replace, pos, state);
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, mask_of};

    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    use super::*;
    use mcrs_minecraft_worldgen_fixtures::{AIR, FakeVolume};

    const STONE: VoxelId = VoxelId(1);
    const COBBLE: VoxelId = VoxelId(2);
    const MOSSY: VoxelId = VoxelId(3);
    const SPAWNER: VoxelId = VoxelId(4);
    const CAVE_AIR: VoxelId = VoxelId(5);
    const TORCH: VoxelId = VoxelId(6);
    const CHEST_NORTH: VoxelId = VoxelId(10);

    fn with_site<T>(
        volume: &mut FakeVolume,
        rng: &mut WorldgenRandom,
        run: impl FnOnce(&mut Site<'_, FakeVolume>) -> T,
    ) -> T {
        let states = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        run(&mut Site {
            volume,
            states: &states,
            denied: &mut denied,
            rng,
        })
    }

    fn room() -> CompiledMonsterRoom {
        CompiledMonsterRoom {
            cobblestone: COBBLE,
            mossy_cobblestone: MOSSY,
            spawner: SPAWNER,
            chest_facing: [CHEST_NORTH, VoxelId(11), VoxelId(12), VoxelId(13)],
            chest_states: mask_of([CHEST_NORTH, VoxelId(11), VoxelId(12), VoxelId(13)]),
            spawner_states: mask_of([SPAWNER]),
            cannot_replace: StateMask::default(),
        }
    }

    fn cave() -> FakeVolume {
        let mut volume = FakeVolume::default();
        volume.world.cave_air = CAVE_AIR;
        volume.world.air_states = mask_of([AIR, CAVE_AIR]);
        volume.world.solid = mask_of([STONE, COBBLE, MOSSY]);
        volume.world.solid_render = mask_of([STONE, COBBLE, MOSSY]);
        volume.world.sturdy_up = mask_of([STONE]);
        volume
    }

    const ORIGIN: BlockPos = BlockPos::new(0, 20, 0);

    fn stone_with_one_hole() -> FakeVolume {
        let mut volume = cave();
        for x in -12..=12 {
            for z in -12..=12 {
                for y in 0..=40 {
                    volume.blocks.insert((x, y, z), STONE);
                }
            }
        }
        for dy in 0..=1 {
            volume.blocks.insert((0, ORIGIN.y + dy, -3), AIR);
            volume.blocks.insert((0, ORIGIN.y + dy, -4), AIR);
        }
        volume
    }

    #[test]
    fn a_sealed_box_has_no_hole_and_places_nothing() {
        let mut volume = cave();
        for x in -12..=12 {
            for z in -12..=12 {
                for y in 0..=40 {
                    volume.blocks.insert((x, y, z), STONE);
                }
            }
        }
        let mut rng = WorldgenRandom::new(7);
        assert!(!with_site(
            &mut volume,
            &mut rng,
            |site| place_monster_room(&room(), site, ORIGIN)
        ));
        assert!(volume.block_entities.is_empty());
    }

    #[test]
    fn a_rejected_room_spends_two_draws() {
        let mut volume = cave();
        let mut rng = WorldgenRandom::new(7);
        let mut replay = rng.clone();
        with_site(&mut volume, &mut rng, |site| {
            place_monster_room(&room(), site, ORIGIN)
        });
        replay.next_i32_bound(2);
        replay.next_i32_bound(2);
        assert_eq!(rng, replay);
    }

    #[test]
    fn room_draw_count_anchor() {
        let mut volume = stone_with_one_hole();
        let mut rng = WorldgenRandom::new(0x5eed_2024);
        let mut replay = rng.clone();
        assert!(with_site(&mut volume, &mut rng, |site| place_monster_room(
            &room(),
            site,
            ORIGIN
        )));
        assert_eq!(volume.voxel_in_area(ORIGIN), SPAWNER);
        let spawner = volume
            .block_entities
            .iter()
            .find(|entity| matches!(entity, GeneratedBlockEntity::MobSpawner { .. }))
            .expect("a monster room always leaves a spawner");
        assert_eq!(spawner.position(), ORIGIN);
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, ORIGIN.y + 1, 0)),
            CAVE_AIR
        );
        let floor = volume.voxel_in_area(BlockPos::new(0, ORIGIN.y - 1, 0));
        assert!(floor == COBBLE || floor == MOSSY, "floor was {floor:?}");

        replay.next_i32_bound(2);
        replay.next_i32_bound(2);
        assert_ne!(rng, replay, "the room draws well past its two radii");
        assert_eq!(rng.next_java_long(), ROOM_PIN);
    }

    const ROOM_PIN: i64 = 5307551557076359088;

    fn bonus() -> CompiledBonusChest {
        CompiledBonusChest {
            chest: CHEST_NORTH,
            torch: TORCH,
        }
    }

    #[test]
    fn bonus_chest_spends_two_shuffles_and_one_long() {
        let mut volume = cave();
        for x in -2..18 {
            for z in -2..18 {
                volume.heights.insert((x, z), 64);
                volume.blocks.insert((x, 63, z), STONE);
            }
        }
        let mut rng = WorldgenRandom::new(99);
        let mut replay = rng.clone();
        assert!(with_site(&mut volume, &mut rng, |site| place_bonus_chest(
            &bonus(),
            site,
            BlockPos::new(8, 64, 8)
        )));
        for _ in 0..2 {
            for i in (2..=16).rev() {
                replay.next_i32_bound(i);
            }
        }
        replay.next_java_long();
        assert_eq!(rng, replay, "bonus chest draw sequence");
        assert_eq!(volume.block_entities.len(), 1);
        let pos = volume.block_entities[0].position();
        assert_eq!(volume.voxel_in_area(pos), CHEST_NORTH);
        for side in Direction::HORIZONTAL {
            let torch = pos + side.normal();
            assert_eq!(volume.voxel_in_area(torch), TORCH);
        }
    }

    #[test]
    fn bonus_chest_finds_nothing_in_a_solid_column() {
        let mut volume = cave();
        for x in 0..16 {
            for z in 0..16 {
                volume.heights.insert((x, z), 64);
                volume.blocks.insert((x, 64, z), STONE);
            }
        }
        let mut rng = WorldgenRandom::new(99);
        assert!(!with_site(&mut volume, &mut rng, |site| place_bonus_chest(
            &bonus(),
            site,
            BlockPos::new(8, 64, 8)
        )));
        assert!(volume.block_entities.is_empty());
    }
}

use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block_entity::{JigsawFront, Loaded, SavedBlockEntity, is_loot_container};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Mirror;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource::ResourceKey;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, FeatureCompileError};
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_minecraft_worldgen_feature::template::{FrozenTemplate, TemplateManifest, transform};
use mcrs_minecraft_worldgen_structure::piece::{IglooPiece, IglooTemplate, ShipwreckPiece};
use mcrs_minecraft_worldgen_template_place::{
    CompiledChain, EntitySpawning, PieceTarget, PosedTemplate, block_mask, ignore_blocks,
    place_positional, put_loot_table, state,
};
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;

pub fn ignore_structure_and_air(
    blocks: &impl BlockResolver,
) -> Result<CompiledChain, FeatureCompileError> {
    ignore_blocks(blocks, &[Block::StructureBlock, Block::Air])
}

pub fn seed_container_loot<W: WorldGenVolume>(
    site: &mut Site<'_, W>,
    pos: BlockPos,
    loot_table: ResourceKey<'static, mcrs_minecraft_loot::registry_keys::LootTable>,
    takes_table: impl Fn(BlockEntityType) -> bool,
) {
    let state = site.get(pos);
    let Some(kind) = site
        .states
        .block_entity_of(state)
        .filter(|kind| takes_table(*kind))
    else {
        return;
    };
    let seed = site.rng.next_java_long();
    let mut compound = site
        .volume
        .block_entity(pos)
        .ok()
        .flatten()
        .filter(|held| held.kind() == Some(kind))
        .map(|held| held.saved().clone())
        .unwrap_or_default();
    put_loot_table(&mut compound, loot_table.to_string(), seed);
    let Loaded { entity, fault } =
        SavedBlockEntity::read_placed(compound, kind, pos, JigsawFront::default());
    if let Some(error) = fault {
        tracing::warn!(%error, "a container of a data marker did not load fully");
    }
    site.place_block_entity(pos, entity);
}

fn shipwreck_loot(
    marker: &str,
) -> Option<ResourceKey<'static, mcrs_minecraft_loot::registry_keys::LootTable>> {
    Some(match marker {
        "map_chest" => mcrs_minecraft_loot::loot_table_keys::CHESTS_SHIPWRECK_MAP,
        "treasure_chest" => mcrs_minecraft_loot::loot_table_keys::CHESTS_SHIPWRECK_TREASURE,
        "supply_chest" => mcrs_minecraft_loot::loot_table_keys::CHESTS_SHIPWRECK_SUPPLY,
        _ => return None,
    })
}

pub fn paint_shipwreck<W: WorldGenVolume>(
    chain: &CompiledChain,
    template: &FrozenTemplate,
    manifest: &TemplateManifest,
    piece: &ShipwreckPiece,
    target: &mut PieceTarget<'_, W>,
) {
    let posed = PosedTemplate {
        template,
        jigsaws: &manifest.jigsaws,
        position: piece.placed_position(),
        rotation: piece.rotation,
        mirror: Mirror::None,
        pivot: ShipwreckPiece::PIVOT,
    };
    let Some(palette) = place_positional(
        posed,
        chain,
        LiquidSettings::ApplyWaterlogging,
        EntitySpawning::Spawn,
        target,
    ) else {
        return;
    };
    let markers = manifest.markers.get(palette).map_or(&[][..], Vec::as_slice);
    for (pos, marker) in posed.markers(markers, Some(target.clip)) {
        if let Some(loot) = shipwreck_loot(marker) {
            seed_container_loot(
                &mut target.site,
                (pos - IVec3::Y).into(),
                loot,
                is_loot_container,
            );
        }
    }
}

#[derive(Clone)]
pub struct IglooBlocks {
    chain: CompiledChain,
    snow_block: VoxelId,
    air: VoxelId,
    ladder: StateMask,
}

impl IglooBlocks {
    pub fn compile(blocks: &impl BlockResolver) -> Result<Self, FeatureCompileError> {
        Ok(IglooBlocks {
            chain: ignore_blocks(blocks, &[Block::StructureBlock])?,
            snow_block: state(blocks, Block::SnowBlock, &[])?,
            air: state(blocks, Block::Air, &[])?,
            ladder: block_mask(blocks, &[Block::Ladder])?,
        })
    }
}

pub fn paint_igloo<W: WorldGenVolume>(
    b: &IglooBlocks,
    template: &FrozenTemplate,
    manifest: &TemplateManifest,
    piece: &IglooPiece,
    target: &mut PieceTarget<'_, W>,
) {
    if template.palettes.is_empty() {
        return;
    }
    let posed = PosedTemplate {
        template,
        jigsaws: &manifest.jigsaws,
        position: piece.placed_position(),
        rotation: piece.rotation,
        mirror: Mirror::None,
        pivot: piece.template.pivot(),
    };
    let placed = place_positional(
        posed,
        &b.chain,
        LiquidSettings::IgnoreWaterlogging,
        EntitySpawning::Spawn,
        target,
    );
    let site = &mut target.site;
    if let Some(palette) = placed {
        let markers = manifest.markers.get(palette).map_or(&[][..], Vec::as_slice);
        for (pos, marker) in posed.markers(markers, Some(target.clip)) {
            if marker == "chest" {
                site.set(pos.into(), b.air);
                seed_container_loot(
                    site,
                    (pos - IVec3::Y).into(),
                    mcrs_minecraft_loot::loot_table_keys::CHESTS_IGLOO_CHEST,
                    |kind| matches!(kind, BlockEntityType::Chest | BlockEntityType::TrappedChest),
                );
            }
        }
    }
    if piece.template == IglooTemplate::Top {
        let trapdoor = posed.position
            + transform(
                IVec3::new(3, 0, 5),
                posed.mirror,
                posed.rotation,
                posed.pivot,
            );
        let below = BlockPos::from(trapdoor - IVec3::Y);
        if !site.is_air(below) && !site.holds(&b.ladder, below) {
            site.set(trapdoor.into(), b.snow_block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_core::Rotation;
    use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses, StateCount};
    use mcrs_minecraft_worldgen_feature::template::{
        DataMarker, FrozenBlock, FrozenBlockEntity, FrozenPalette,
    };
    use mcrs_minecraft_worldgen_structure::piece_box::PieceBox;
    use mcrs_voxel::BoundingBox;

    const AIR: VoxelId = VoxelId(0);
    const CHEST: VoxelId = VoxelId(1);
    const TRAPPED_CHEST: VoxelId = VoxelId(2);
    const BARREL: VoxelId = VoxelId(3);

    fn template_of_one_container(state: VoxelId, compound: Option<NbtCompound>) -> FrozenTemplate {
        let block = FrozenBlock { pos: [0; 3], state };
        let palette = match compound {
            Some(compound) => {
                let entity = FrozenBlockEntity {
                    compound,
                    front: JigsawFront::default(),
                };
                FrozenPalette::new([], [(block, entity)])
            }
            None => FrozenPalette::new([block], []),
        };
        FrozenTemplate {
            size: [1, 2, 1],
            palettes: vec![palette],
            entities: Vec::new(),
        }
    }

    fn paint_bottom_igloo(template: &FrozenTemplate) -> (BoxRegion, WorldgenRandom) {
        let manifest = TemplateManifest {
            size: [1, 2, 1],
            jigsaws: vec![Vec::new()],
            markers: vec![vec![DataMarker {
                pos: [0, 1, 0],
                metadata: "chest".to_owned(),
            }]],
        };
        let bounds = BoundingBox {
            min: BlockPos::new(0, 0, 0),
            max: BlockPos::new(15, 15, 15),
        };
        let piece = IglooPiece {
            template: IglooTemplate::Bottom,
            position: IVec3::ZERO,
            rotation: Rotation::None,
            bounds: PieceBox {
                min: bounds.min,
                max: bounds.max,
            },
            height: 4,
        };
        let blocks = IglooBlocks {
            chain: Vec::new(),
            snow_block: AIR,
            air: AIR,
            ladder: StateMask::default(),
        };
        let mut region = BoxRegion::new(bounds.min, bounds.max, AIR);
        region.world.state_count = StateCount(4);
        region.world.block_entity_of_state = [
            None,
            Some(BlockEntityType::Chest),
            Some(BlockEntityType::TrappedChest),
            Some(BlockEntityType::Barrel),
        ]
        .into();
        let world = region.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(7);
        paint_igloo(
            &blocks,
            template,
            &manifest,
            &piece,
            &mut PieceTarget {
                site: Site {
                    volume: &mut region,
                    states: &world,
                    denied: &mut denied,
                    rng: &mut rng,
                },
                spawns: &mut Vec::new(),
                clip: bounds,
                reference: IVec3::ZERO,
            },
        );
        (region, rng)
    }

    #[test]
    fn an_igloo_marker_gives_its_table_only_to_a_chest() {
        let table = mcrs_minecraft_loot::loot_table_keys::CHESTS_IGLOO_CHEST.to_string();
        let mut stream = WorldgenRandom::new(7);
        let [first, second, third] = std::array::from_fn(|_| stream.next_java_long());
        let empty = NbtCompound::new;
        let undecodable = || {
            let mut nbt = NbtCompound::new();
            nbt.put_string("Items", "x".to_owned());
            nbt
        };
        let holding = |nbt: &mut NbtCompound, seed: i64| {
            nbt.child_tags.retain(|(key, _)| key != "Items");
            nbt.put_string("LootTable", table.clone());
            nbt.put_long("LootTableSeed", seed);
        };
        for (state, compound, kind, seed, next) in [
            (
                CHEST,
                Some(empty()),
                BlockEntityType::Chest,
                Some(second),
                third,
            ),
            (
                TRAPPED_CHEST,
                Some(empty()),
                BlockEntityType::TrappedChest,
                Some(second),
                third,
            ),
            (
                CHEST,
                Some(undecodable()),
                BlockEntityType::Chest,
                Some(second),
                third,
            ),
            (CHEST, None, BlockEntityType::Chest, Some(first), second),
            (BARREL, Some(empty()), BlockEntityType::Barrel, None, second),
        ] {
            let template = template_of_one_container(state, compound.clone());
            let (region, mut rng) = paint_bottom_igloo(&template);
            let at = BlockPos::new(0, 4, 0);
            let placed =
                |nbt| SavedBlockEntity::read_placed(nbt, kind, at, JigsawFront::default()).entity;
            let mut expected =
                compound.map_or_else(NbtCompound::new, |nbt| placed(nbt).saved().clone());
            if let Some(seed) = seed {
                holding(&mut expected, seed);
            }
            let expected = placed(expected);
            assert_eq!(region.block_entities, [expected], "{kind:?}");
            assert_eq!(rng.next_java_long(), next, "{kind:?}");
        }
    }
}

use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block_entity::{NoLootTable, is_loot_container};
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
    place_positional, state,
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
    let Some(entity) = site.volume.block_entity_mut(pos).ok().flatten() else {
        return;
    };
    if !entity.kind().is_some_and(takes_table) {
        return;
    }
    let seed = site.rng.next_java_long();
    let set = entity
        .modelled_mut()
        .ok_or(NoLootTable)
        .and_then(|entity| entity.set_loot(loot_table.to_string(), seed));
    if let Err(error) = set {
        tracing::warn!(%error, "the loot table of a container was not set");
    }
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
    use mcrs_minecraft_block_entity::{JigsawFront, SavedBlockEntity};
    use mcrs_minecraft_core::Rotation;
    use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{BoxRegion, DeniedAccesses, StateCount, mask_of};
    use mcrs_minecraft_worldgen_feature::template::{DataMarker, FrozenBlock, FrozenPalette};
    use mcrs_minecraft_worldgen_structure::piece_box::PieceBox;
    use mcrs_voxel::BoundingBox;

    const AIR: VoxelId = VoxelId(0);
    const CONTAINER: VoxelId = VoxelId(1);

    fn template_of_one_container(id: &str) -> FrozenTemplate {
        let mut compound = NbtCompound::new();
        compound.put_string("id", id.to_owned());
        for axis in ["x", "y", "z"] {
            compound.put_int(axis, 0);
        }
        let block = FrozenBlock {
            pos: [0; 3],
            state: CONTAINER,
        };
        let entity = SavedBlockEntity::read(compound, |_| JigsawFront::default()).entity;
        FrozenTemplate {
            size: [1, 2, 1],
            palettes: vec![FrozenPalette::new([], [(block, entity)])],
            entities: Vec::new(),
        }
    }

    #[test]
    fn an_igloo_marker_gives_its_table_only_to_a_chest() {
        let table = mcrs_minecraft_loot::loot_table_keys::CHESTS_IGLOO_CHEST.to_string();
        let mut stream = WorldgenRandom::new(7);
        let [_, second, third] = std::array::from_fn(|_| stream.next_java_long());
        for (id, loot, next) in [
            (
                "minecraft:chest",
                (Some(table.as_str()), Some(second)),
                third,
            ),
            (
                "minecraft:trapped_chest",
                (Some(table.as_str()), Some(second)),
                third,
            ),
            ("minecraft:barrel", (None, None), second),
        ] {
            let template = template_of_one_container(id);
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
            region.world.state_count = StateCount(2);
            region.world.has_block_entity = mask_of([CONTAINER.0]);
            let world = region.world.clone();
            let mut denied = DeniedAccesses::default();
            let mut rng = WorldgenRandom::new(7);
            paint_igloo(
                &blocks,
                &template,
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
            let saved: Vec<_> = region
                .block_entities
                .iter()
                .map(|entity| {
                    let saved = entity.saved();
                    (
                        saved.get_string("LootTable"),
                        saved.get_long("LootTableSeed"),
                    )
                })
                .collect();
            assert_eq!(saved, [loot], "{id}");
            assert_eq!(rng.next_java_long(), next, "{id}");
        }
    }
}

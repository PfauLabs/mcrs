use glam::IVec3;
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Mirror;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource::ResourceKey;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::compile::{BlockResolver, FeatureCompileError};
use mcrs_minecraft_worldgen_feature::placer::{Site, StateMask, WorldGenVolume};
use mcrs_minecraft_worldgen_feature::template::{
    FrozenTemplate, TemplateManifest, data_markers, transform,
};
use mcrs_minecraft_worldgen_structure::piece::{IglooPiece, IglooTemplate, ShipwreckPiece};
use mcrs_minecraft_worldgen_template_place::{
    CompiledChain, EntitySpawning, GeneratedEntity, block_mask, ignore_blocks, place_positional,
    state,
};
use mcrs_voxel::{BlockPos, BoundingBox};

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
) {
    let container =
        site.volume
            .block_entity_mut(pos)
            .ok()
            .flatten()
            .and_then(|entity| match entity {
                GeneratedBlockEntity::Chest(container)
                | GeneratedBlockEntity::TrappedChest(container)
                | GeneratedBlockEntity::Barrel(container)
                | GeneratedBlockEntity::Dispenser(container) => Some(container),
                _ => None,
            });
    if let Some(container) = container {
        container.loot_table = Some(loot_table.to_string());
        container.loot_table_seed = site.rng.next_java_long();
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

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one column's paint"
    )
)]
pub fn paint_shipwreck<W: WorldGenVolume>(
    chain: &CompiledChain,
    template: &FrozenTemplate,
    manifest: &TemplateManifest,
    piece: &ShipwreckPiece,
    reference: IVec3,
    clip: BoundingBox,
    site: &mut Site<'_, W>,
    spawns: &mut Vec<GeneratedEntity>,
) {
    let position = piece.placed_position();
    let Some(palette) = place_positional(
        template,
        position,
        piece.rotation,
        Mirror::None,
        ShipwreckPiece::PIVOT,
        clip,
        chain,
        LiquidSettings::ApplyWaterlogging,
        EntitySpawning::Spawn,
        reference,
        site,
        spawns,
    ) else {
        return;
    };
    let markers = manifest.markers.get(palette).map_or(&[][..], Vec::as_slice);
    for (pos, marker) in data_markers(
        markers,
        position,
        Mirror::None,
        piece.rotation,
        ShipwreckPiece::PIVOT,
        Some(clip),
    ) {
        if let Some(loot) = shipwreck_loot(marker) {
            seed_container_loot(site, (pos - IVec3::Y).into(), loot);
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

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one column's paint"
    )
)]
pub fn paint_igloo<W: WorldGenVolume>(
    b: &IglooBlocks,
    template: &FrozenTemplate,
    manifest: &TemplateManifest,
    piece: &IglooPiece,
    reference: IVec3,
    clip: BoundingBox,
    site: &mut Site<'_, W>,
    spawns: &mut Vec<GeneratedEntity>,
) {
    if template.palettes.is_empty() {
        return;
    }
    let position = piece.placed_position();
    let pivot = piece.template.pivot();
    let placed = place_positional(
        template,
        position,
        piece.rotation,
        Mirror::None,
        pivot,
        clip,
        &b.chain,
        LiquidSettings::IgnoreWaterlogging,
        EntitySpawning::Spawn,
        reference,
        site,
        spawns,
    );
    if let Some(palette) = placed {
        let markers = manifest.markers.get(palette).map_or(&[][..], Vec::as_slice);
        for (pos, marker) in data_markers(
            markers,
            position,
            Mirror::None,
            piece.rotation,
            pivot,
            Some(clip),
        ) {
            if marker == "chest" {
                site.set(pos.into(), b.air);
                seed_container_loot(
                    site,
                    (pos - IVec3::Y).into(),
                    mcrs_minecraft_loot::loot_table_keys::CHESTS_IGLOO_CHEST,
                );
            }
        }
    }
    if piece.template == IglooTemplate::Top {
        let trapdoor =
            position + transform(IVec3::new(3, 0, 5), Mirror::None, piece.rotation, pivot);
        let below = BlockPos::from(trapdoor - IVec3::Y);
        if !site.is_air(below) && !site.holds(&b.ladder, below) {
            site.set(trapdoor.into(), b.snow_block);
        }
    }
}

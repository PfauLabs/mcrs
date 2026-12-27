use glam::IVec3;
use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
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
    let Some(entity) = site.volume.block_entity_mut(pos).ok().flatten() else {
        return;
    };
    let container = matches!(
        entity.kind(),
        Some(
            BlockEntityType::Chest
                | BlockEntityType::TrappedChest
                | BlockEntityType::Barrel
                | BlockEntityType::Dispenser
        )
    );
    if !container {
        return;
    }
    let seed = site.rng.next_java_long();
    let seeded = entity.change(|typed| {
        if let Some((table, held)) = typed.loot_mut() {
            *table = Some(loot_table.to_string());
            *held = seed;
        }
    });
    if let Err(error) = seeded {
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
            seed_container_loot(&mut target.site, (pos - IVec3::Y).into(), loot);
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

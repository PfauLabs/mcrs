use glam::IVec3;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::{Random, block_pos_seed};
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_minecraft_worldgen_feature::template::{
    DataMarker, FrozenTemplate, JigsawBlock, data_markers,
};
use mcrs_voxel::BoundingBox;

use crate::entity::GeneratedEntity;
use crate::template::{CompiledChain, EntitySpawning, Placement, SettingsRandom, place_template};

#[derive(Clone, Copy)]
pub struct PosedTemplate<'a> {
    pub template: &'a FrozenTemplate,
    pub jigsaws: &'a [Vec<JigsawBlock>],
    pub position: IVec3,
    pub rotation: Rotation,
    pub mirror: Mirror,
    pub pivot: IVec3,
}

impl PosedTemplate<'_> {
    pub fn markers<'m>(
        &self,
        markers: &'m [DataMarker],
        clip: Option<BoundingBox>,
    ) -> impl Iterator<Item = (IVec3, &'m str)> + 'm {
        data_markers(
            markers,
            self.position,
            self.mirror,
            self.rotation,
            self.pivot,
            clip,
        )
    }
}

pub struct PieceTarget<'a, W> {
    pub site: Site<'a, W>,
    pub spawns: &'a mut Vec<GeneratedEntity>,
    pub clip: BoundingBox,
    pub reference: IVec3,
}

pub fn place_positional<W: WorldGenVolume>(
    posed: PosedTemplate<'_>,
    chain: &CompiledChain,
    liquid: LiquidSettings,
    entities: EntitySpawning,
    target: &mut PieceTarget<'_, W>,
) -> Option<usize> {
    let PosedTemplate {
        template,
        jigsaws,
        position,
        rotation,
        mirror,
        pivot,
    } = posed;
    if template.palettes.is_empty() {
        return None;
    }
    let palette = LegacyRandom::new(block_pos_seed(position))
        .next_i32_bound(template.palettes.len() as i32) as usize;
    place_template(
        &Placement {
            template,
            jigsaws: jigsaws.get(palette).map_or(&[][..], Vec::as_slice),
            palette,
            position,
            reference: target.reference,
            rotation,
            mirror,
            pivot,
            random: SettingsRandom::Positional,
            clip: Some(target.clip),
            chain,
            liquid,
            entities,
        },
        &mut target.site,
        target.spawns,
    )
    .then_some(palette)
}

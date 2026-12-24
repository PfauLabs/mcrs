use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::SectionMasks;
use mcrs_minecraft_collision_world::WorldBorder;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_mob_ai::BuildHeight;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_minecraft_volume::SectionBlocks;
use mcrs_minecraft_volume::Unavailable;
use mcrs_minecraft_volume::Volume;
use mcrs_voxel::BlockStateId;
use mcrs_voxel::LocalPos;
use mcrs_voxel::SectionPos;

pub(crate) struct SightBlocks<'a>(pub(crate) &'a DimensionView<'a>);

pub(crate) struct SightSection<'s>(<DimensionView<'s> as BlockVolume>::Section<'s>);

impl SightBlocks<'_> {
    pub(crate) fn build_height(&self) -> BuildHeight {
        let bounds = self.0.bounds();
        BuildHeight {
            min: bounds.min.y,
            max: bounds.max.y,
        }
    }
}

impl CollisionWorld for SightBlocks<'_> {
    type Section<'s>
        = SightSection<'s>
    where
        Self: 's;

    fn section(&self, at: SectionPos) -> SectionLookup<Self::Section<'_>> {
        match self.0.section(at) {
            Ok(blocks) => SectionLookup::Loaded(SightSection(blocks)),
            Err(Unavailable::Outside) => SectionLookup::Outside,
            Err(Unavailable::Unloaded | Unavailable::Foreign) => SectionLookup::Unloaded,
        }
    }

    fn border(&self) -> Option<&WorldBorder> {
        None
    }
}

impl CollisionSection for SightSection<'_> {
    fn masks(&self) -> Option<&SectionMasks> {
        None
    }

    fn state(&self, at: LocalPos) -> BlockStateId {
        self.0.get(at)
    }
}

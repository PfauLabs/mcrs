use bevy_ecs::prelude::{Query, With};
use mcrs_minecraft_engine_column_lifecycle as column_lifecycle;
use mcrs_minecraft_engine_column_lifecycle::{BlockTicking, OwnedColumns};
use mcrs_minecraft_engine_section::DimensionViewMut;
use mcrs_minecraft_random_tick::TickingSectionMut;
use mcrs_minecraft_simulation::{SectionProperties, SimulatedSections};
use mcrs_minecraft_volume::{
    Access, BlockVolume, BlockVolumeMut, ColumnLayout, Denied, Unavailable, Volume,
};
use mcrs_minecraft_volume_paletted::{PalettedSection, PalettedSectionMut};
use mcrs_voxel::{BoundingBox, ColumnPos, SectionPos};

pub struct CellVolume<'v, 'a> {
    pub view: DimensionViewMut<'a>,
    pub owned: Option<&'v OwnedColumns>,
    pub ticking: &'v TickingSections<'v, 'v>,
}

pub(crate) type TickingSections<'w, 's> = Query<'w, 's, (), With<BlockTicking>>;

impl CellVolume<'_, '_> {
    fn owns(&self, section: SectionPos) -> bool {
        column_lifecycle::owns(self.owned, ColumnPos::from(section))
    }
}

impl Volume for CellVolume<'_, '_> {
    fn bounds(&self) -> BoundingBox {
        self.view.bounds()
    }

    fn access(&self, section: SectionPos) -> Access {
        match self.view.access(section) {
            Access::Write if !self.owns(section) => Access::Read,
            access => access,
        }
    }

    fn column_layout(&self) -> Option<ColumnLayout> {
        self.view.column_layout()
    }
}

impl SimulatedSections for CellVolume<'_, '_> {
    fn properties(&self, section: SectionPos) -> SectionProperties {
        if self.access(section) != Access::Write {
            return SectionProperties::empty();
        }
        let loaded = SectionProperties::ACCEPTS_TICKS | SectionProperties::BROADCASTS_CHANGES;
        let ticking = self
            .view
            .section_entity(section)
            .is_some_and(|entity| self.ticking.contains(entity));
        if ticking {
            loaded
                | SectionProperties::RUNS_SCHEDULED_TICKS
                | SectionProperties::DELIVERS_BLOCK_EVENTS
        } else {
            loaded
        }
    }
}

impl BlockVolume for CellVolume<'_, '_> {
    type Section<'b>
        = PalettedSection<'b>
    where
        Self: 'b;

    fn section(&self, at: SectionPos) -> Result<PalettedSection<'_>, Unavailable> {
        self.view.section(at)
    }
}

impl BlockVolumeMut for CellVolume<'_, '_> {
    type SectionMut<'b>
        = TickingSectionMut<'b, PalettedSectionMut<'b>>
    where
        Self: 'b;

    fn section_mut(&mut self, at: SectionPos) -> Result<Self::SectionMut<'_>, Denied> {
        if !self.owns(at) {
            return Err(Denied::ReadOnly);
        }
        self.view.section_mut(at)
    }
}

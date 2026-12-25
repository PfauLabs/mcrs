use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BoundingBox, SectionPos};

use crate::column::Column;
use crate::section::StoredBlocks;

pub trait Columns {
    fn extent(&self) -> Option<ColumnLayout>;

    fn column(&self, sx: i32, sz: i32) -> Option<&Column>;

    #[inline]
    fn stored_blocks(&self, at: SectionPos) -> Option<&StoredBlocks> {
        self.column(at.x, at.z)?.stored_blocks(at.y)
    }
}

pub fn column_bounds(layout: Option<ColumnLayout>) -> BoundingBox {
    let (min_y, max_y) = layout.map_or((0, -1), |layout| {
        let min_y = layout.min_y();
        (
            min_y,
            min_y
                .saturating_add_unsigned(layout.height().get())
                .saturating_sub(1),
        )
    });
    BoundingBox {
        min: BlockPos::new(i32::MIN, min_y, i32::MIN),
        max: BlockPos::new(i32::MAX, max_y, i32::MAX),
    }
}

#[macro_export]
macro_rules! column_volume {
    ($store:ty) => {
        impl ::mcrs_minecraft_volume::Volume for $store {
            fn bounds(&self) -> ::mcrs_voxel::BoundingBox {
                $crate::column_bounds($crate::Columns::extent(self))
            }

            fn access(&self, at: ::mcrs_voxel::SectionPos) -> ::mcrs_minecraft_volume::Access {
                let inside = $crate::Columns::extent(self)
                    .is_some_and(|layout| layout.contains_section_y(at.y));
                if !inside {
                    ::mcrs_minecraft_volume::Access::Outside
                } else if $crate::Columns::column(self, at.x, at.z).is_some() {
                    ::mcrs_minecraft_volume::Access::Read
                } else {
                    ::mcrs_minecraft_volume::Access::Unloaded
                }
            }
        }

        impl ::mcrs_minecraft_volume::BlockVolume for $store {
            type Section<'a> = ::mcrs_minecraft_volume::DenseSection<'a>;

            #[inline]
            fn section(
                &self,
                at: ::mcrs_voxel::SectionPos,
            ) -> Result<
                ::mcrs_minecraft_volume::DenseSection<'_>,
                ::mcrs_minecraft_volume::Unavailable,
            > {
                ::mcrs_minecraft_volume::Volume::access(self, at).check_read()?;
                Ok($crate::Columns::stored_blocks(self, at)
                    .map_or(::mcrs_minecraft_volume::DenseSection::air(), |blocks| {
                        ::mcrs_minecraft_volume::DenseSection(&blocks.cells)
                    }))
            }
        }

        impl ::mcrs_minecraft_volume::SectionVolume for $store {}

        impl ::mcrs_minecraft_volume::LightVolume for $store {
            #[inline]
            fn light(
                &self,
                at: ::mcrs_voxel::BlockPos,
            ) -> Result<u8, ::mcrs_minecraft_volume::Unavailable> {
                let section = ::mcrs_voxel::SectionPos::from(at);
                let column = $crate::Columns::column(self, section.x, section.z)
                    .ok_or(::mcrs_minecraft_volume::Unavailable::Unloaded)?;
                Ok(column.light(section.y, ::mcrs_voxel::LocalPos::from(at).index()))
            }
        }

        impl ::mcrs_minecraft_volume::BiomeVolume for $store {
            fn biome_at(
                &self,
                at: ::mcrs_voxel::BlockPos,
            ) -> Result<u16, ::mcrs_minecraft_volume::Unavailable> {
                let section = ::mcrs_voxel::SectionPos::from(at);
                ::mcrs_minecraft_volume::Volume::access(self, section).check_read()?;
                let cell = ::mcrs_voxel::LocalPos::from(at);
                $crate::Columns::column(self, section.x, section.z)
                    .and_then(|column| column.section(section.y))
                    .map(|stored| u16::from(stored.biomes.get_local(cell)))
                    .ok_or(::mcrs_minecraft_volume::Unavailable::Outside)
            }

            fn uniform_biome(&self, at: ::mcrs_voxel::SectionPos) -> Option<u16> {
                $crate::Columns::column(self, at.x, at.z)?
                    .section(at.y)?
                    .uniform_biome()
                    .map(u16::from)
            }
        }
    };
}

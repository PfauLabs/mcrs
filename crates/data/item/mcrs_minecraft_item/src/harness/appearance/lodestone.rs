use crate::component::{GlobalPos, LodestoneTracker};
use crate::harness::Sample;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, INT_ARRAY_ID, STRING_ID};
use mcrs_voxel::BlockPos;

impl Sample for LodestoneTracker {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if self.target.is_some() {
            tags.extend([
                ("target", COMPOUND_ID),
                ("target.dimension", STRING_ID),
                ("target.pos", INT_ARRAY_ID),
                ("tracked", BYTE_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            LodestoneTracker::default(),
            LodestoneTracker {
                target: Some(GlobalPos {
                    dimension: mcrs_minecraft_dimension_key::dimension_keys::THE_NETHER.into(),
                    pos: BlockPos::new(1, -2, 3),
                }),
                tracked: false,
            },
        ]
    }
}

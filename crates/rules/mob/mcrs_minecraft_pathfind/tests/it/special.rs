use glam::DVec3;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_shape::{
    Aabb, BlockFlags, BlockMotion, CollisionTable, CollisionTableBuilder, InsideBoxes,
    InsideEffect, PathType, StateFluid, StateSpec,
};
use mcrs_minecraft_pathfind::{PathTypeTable, PathTypeTableError, StateFlags};
use mcrs_voxel::BlockStateId;
use std::collections::HashMap;

pub fn table(
    collision: &CollisionTable,
    water: Option<BlockStateId>,
) -> Result<PathTypeTable, PathTypeTableError> {
    let flags = (0..collision.len())
        .map(|index| {
            if index == 0 {
                StateFlags::AIR.union(StateFlags::LAND_PATHFINDABLE)
            } else if water.is_some_and(|water| water.index() == index) {
                StateFlags::FLOATABLE_FLUID.union(StateFlags::LAND_PATHFINDABLE)
            } else {
                StateFlags::default()
            }
        })
        .collect::<Vec<_>>();
    PathTypeTable::new(collision, &flags)
}

pub struct Special {
    pub tables: Tables,
    pub types: PathTypeTable,
    states: HashMap<PathType, BlockStateId>,
}

impl Special {
    pub fn new() -> Option<Self> {
        use PathType::{
            Blocked, DamageCautious, Damaging, DoorIronClosed, DoorOpen, DoorWoodClosed, DropDown,
            Fence, Fire, Lava, Leaves, Open, PowderSnow, Rail, Sticky, Water,
        };
        let mut builder = CollisionTableBuilder::new();
        let states: HashMap<PathType, BlockStateId> = [
            Open,
            Blocked,
            Fire,
            DropDown,
            Water,
            DoorWoodClosed,
            DoorOpen,
            Rail,
            Damaging,
            Sticky,
            PowderSnow,
            Fence,
            DoorIronClosed,
            Lava,
            DamageCautious,
            Leaves,
        ]
        .into_iter()
        .map(|path| {
            let boxes = match path {
                Blocked | Fire | Sticky => vec![Aabb::new(DVec3::ZERO, DVec3::ONE)],
                DoorWoodClosed | DoorIronClosed | DropDown => {
                    vec![Aabb::new(DVec3::ZERO, DVec3::new(1.0, 1.0, 0.1875))]
                }
                Fence => vec![Aabb::new(
                    DVec3::splat(0.375),
                    DVec3::new(0.625, 1.5, 0.625),
                )],
                _ => Vec::new(),
            };
            let id = builder.push(StateSpec {
                boxes: &boxes,
                context: None,
                flags: BlockFlags::empty(),
                inside: InsideEffect::None,
                inside_shape: InsideBoxes::FullCube,
                motion: BlockMotion::DEFAULT,
                path,
                fluid: StateFluid::EMPTY,
            })?;
            Some((path, id))
        })
        .collect::<Option<_>>()?;
        let tables = Tables::new(builder.build());
        let types = table(&tables.collision, states.get(&Water).copied()).ok()?;
        Some(Self {
            tables,
            types,
            states,
        })
    }

    pub fn id(&self, kind: PathType) -> Option<BlockStateId> {
        self.states.get(&kind).copied()
    }
}

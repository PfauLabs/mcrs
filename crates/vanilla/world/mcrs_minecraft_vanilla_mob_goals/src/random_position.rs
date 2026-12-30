use glam::DVec3;
use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_mob_ai::CellFlags;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::GroundCell;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SearchRange {
    pub horizontal: u32,
    pub vertical: u32,
}

impl SearchRange {
    #[must_use]
    pub const fn new(horizontal: u32, vertical: u32) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

const TRIES: u32 = 10;

const PREFERRED_WALK_VALUE: f32 = 10.0;
const OTHER_WALK_VALUE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WalkValue {
    PreferGrass,
    PreferMycelium,
    NoPreference,
}

impl WalkValue {
    fn of(self, cell: GroundCell) -> f32 {
        let preferred = match self {
            Self::PreferGrass => CellFlags::GRASS_FLOOR,
            Self::PreferMycelium => CellFlags::MYCELIUM_FLOOR,
            Self::NoPreference => return 0.0,
        };
        if cell.flags.contains(preferred) {
            PREFERRED_WALK_VALUE
        } else {
            OTHER_WALK_VALUE
        }
    }
}

pub(crate) fn default_search<W: GoalWorld + ?Sized>(
    world: &W,
    feet: DVec3,
    range: SearchRange,
    walk: WalkValue,
    random: &mut KeyedRandom,
) -> Option<DVec3> {
    best_of_tries(feet, range, random, |candidate| {
        let cell = world.cell(candidate);
        let valid = world.build_height().contains(&candidate.y)
            && cell.flags.contains(CellFlags::STABLE_FLOOR)
            && cell.malus == 0.0;
        valid.then_some((candidate, walk.of(cell)))
    })
}

pub(crate) fn land_search<W: GoalWorld + ?Sized>(
    world: &W,
    feet: DVec3,
    range: SearchRange,
    walk: WalkValue,
    random: &mut KeyedRandom,
) -> Option<DVec3> {
    let height = world.build_height();
    best_of_tries(feet, range, random, |mut candidate| {
        if !height.contains(&candidate.y) {
            return None;
        }
        let mut cell = world.cell(candidate);
        if !cell.flags.contains(CellFlags::STABLE_FLOOR) {
            return None;
        }
        while cell.flags.contains(CellFlags::LEGACY_SOLID) && candidate.y <= *height.end() {
            candidate = candidate.offset(0, 1, 0);
            cell = world.cell(candidate);
        }
        let valid = !cell.flags.contains(CellFlags::WATER) && cell.malus == 0.0;
        valid.then_some((candidate, walk.of(cell)))
    })
}

fn best_of_tries(
    feet: DVec3,
    range: SearchRange,
    random: &mut KeyedRandom,
    mut judge: impl FnMut(BlockPos) -> Option<(BlockPos, f32)>,
) -> Option<DVec3> {
    let mut best: Option<(BlockPos, f32)> = None;
    for _ in 0..TRIES {
        let a = random.symmetric(range.horizontal);
        let b = random.symmetric(range.vertical);
        let c = random.symmetric(range.horizontal);
        let candidate = BlockPos::from(DVec3::new(
            feet.x + f64::from(a),
            feet.y + f64::from(b),
            feet.z + f64::from(c),
        ));
        let Some((position, value)) = judge(candidate) else {
            continue;
        };
        if best.is_none_or(|(_, best_value)| value > best_value) {
            best = Some((position, value));
        }
    }
    best.map(|(position, _)| position.bottom_centre())
}

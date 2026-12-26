use glam::DVec3;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::mix;

use crate::TestBlocks;
use crate::TestWorld;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_query::NoBodies;
use mcrs_minecraft_collision_query::PushTargets;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::TeamSlot;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_entity_tick::BlockAction;

pub struct TestFixture {
    pub blocks: TestBlocks,
    pub tables: Tables,
    pub world: TestWorld,
    pub scratch: Scratch,
    pub actions: Vec<BlockAction>,
}

impl TestFixture {
    #[must_use]
    pub fn new() -> Self {
        let blocks = TestBlocks::new();
        let tables = Tables::new(blocks.table.clone());
        Self {
            blocks,
            tables,
            world: TestWorld::new(),
            scratch: Scratch::new(),
            actions: Vec::new(),
        }
    }

    #[must_use]
    pub fn view(&self) -> View<'_, TestWorld, NoBodies> {
        View::new(&self.world, &NoBodies, &self.tables)
    }

    #[must_use]
    pub fn query_entity(position: DVec3) -> QueryEntity {
        QueryEntity {
            key: EntityUuid::from_u128(0),
            position,
            fall_distance: 0.0,
            shift: false,
            powder_snow_solid: false,
            walks_on_powder_snow: false,
        }
    }

    #[must_use]
    pub fn mob(index: u32, x: f64, z: f64) -> GridRow {
        let id = EntityId(index + 1);
        GridRow {
            position: DVec3::new(x, 0.0, z),
            previous: DVec3::new(x, 0.0, z),
            half_width: 0.3,
            height: 1.95,
            key: EntityUuid::from_u128(u128::from(index)),
            id,
            host: u64::from(index),
            root_vehicle: id,
            team: TeamSlot::default(),
            flags: GridFlags::PUSHABLE,
            push_targets: PushTargets::Each,
        }
    }
}

impl Default for TestFixture {
    fn default() -> Self {
        Self::new()
    }
}

pub struct TestRng(pub u64);

impl TestRng {
    fn next_u64(&mut self) -> u64 {
        let value = mix(self.0);
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        value
    }

    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64)
    }

    pub fn below(&mut self, count: usize) -> usize {
        (self.next_u64() % count as u64) as usize
    }

    pub fn chance(&mut self, numerator: u64, denominator: u64) -> bool {
        self.next_u64() % denominator < numerator
    }
}

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_mob_navigation::MobNavigationPlugin;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_minecraft_mob_view::Progress;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_volume::Denied;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use crate::floor::FLOOR;
use crate::test_scene::TestScene;

pub struct Errands {
    pub scene: TestScene,
    pub blocks: TestBlocks,
    pub tick: i64,
    orders: EntityHashMap<OrderId>,
}

impl Errands {
    pub const PLAYER: EntityUuid = EntityUuid::from_u128(u128::MAX);

    #[must_use]
    pub fn block(at: [i32; 3]) -> BlockPos {
        BlockPos::new(at[0], FLOOR + at[1], at[2])
    }

    #[must_use]
    pub fn to(at: [i32; 3]) -> PathTarget {
        PathTarget::Block(Self::block(at))
    }

    pub fn new(half: i32) -> Self {
        let mut scene = TestScene::new(half, 0, 0, 1);
        scene.app.add_plugins(MobNavigationPlugin);
        Self {
            scene,
            blocks: TestBlocks::new(),
            tick: 0,
            orders: EntityHashMap::default(),
        }
    }

    pub fn fill(
        &mut self,
        min: [i32; 3],
        max: [i32; 3],
        state: BlockStateId,
    ) -> Result<(), Denied> {
        for x in min[0]..=max[0] {
            for y in min[1]..=max[1] {
                for z in min[2]..=max[2] {
                    self.scene
                        .place_block(BlockPos::new(x, FLOOR + y, z), state)?;
                }
            }
        }
        Ok(())
    }

    pub fn pig(&mut self, key: u32, at: [i32; 3]) -> Entity {
        let pig = self.scene.spawn(
            EntityId(key),
            EntityUuid::from_u128(u128::from(key)),
            BodyStart::at(Self::block(at).bottom_centre()),
            EntityType::Pig,
        );
        let world = self.scene.app.world_mut();
        world.entity_mut(pig).insert_if_new(Navigation::default());
        pig
    }

    pub fn player(&mut self, at: [i32; 3]) -> Entity {
        self.scene
            .app
            .world_mut()
            .spawn((
                Player,
                Owner(PlayerSession(1)),
                Self::PLAYER,
                Transform {
                    translation: Self::block(at).bottom_centre(),
                    ..Transform::IDENTITY
                },
                Pose::Standing,
            ))
            .id()
    }

    pub fn order(&mut self, pig: Entity, target: PathTarget, reach: u32) {
        let mut order = PathOrder::to(target);
        order.reach = reach;
        self.go(pig, order);
    }

    pub fn go(&mut self, pig: Entity, order: PathOrder) {
        let world = self.scene.app.world_mut();
        if let Some(navigation) = world.get_mut::<Navigation>(pig) {
            let id = navigation.into_inner().go(order);
            self.orders.insert(pig, id);
        }
    }

    pub fn progress(&mut self, pig: Entity) -> Option<Progress> {
        let navigation = self.scene.app.world().get::<Navigation>(pig)?;
        if let Some((id, _)) = navigation.order() {
            self.orders.insert(pig, id);
        }
        let last = self.orders.get(&pig);
        Some(last.map_or(Progress::Idle, |&id| navigation.progress(id)))
    }

    pub fn set_attribute(&mut self, pig: Entity, attribute: Attribute, base: f64) {
        self.scene.app.world_mut().trigger(AttributeEdit::instance(
            pig,
            attribute,
            InstanceEdit::SetBase(base),
        ));
    }

    pub fn write_body(&mut self, pig: Entity, write: BodyWrite) {
        self.scene
            .app
            .world_mut()
            .write_message(BodyRequest::new(pig, write));
    }

    pub fn move_player(&mut self, player: Entity, to: DVec3) {
        if let Some(mut transform) = self.scene.app.world_mut().get_mut::<Transform>(player) {
            let moved = Transform {
                translation: to,
                ..*transform
            };
            transform.set_if_neq(moved);
        }
    }

    pub fn position(&self, pig: Entity) -> Option<DVec3> {
        self.scene.body(pig).map(|body| body.position)
    }

    pub fn step(&mut self) {
        self.tick += 1;
        self.scene
            .app
            .world_mut()
            .insert_resource(GameTime(self.tick));
        self.scene.step();
    }

    pub fn steps(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step();
        }
    }

    pub fn run_until_the_order_ends(&mut self, pig: Entity, ticks: u32) -> Vec<BlockPos> {
        let mut visited = Vec::new();
        for _ in 0..ticks {
            self.step();
            let at = self.position(pig).map(BlockPos::from);
            if visited.last() != at.as_ref() {
                visited.extend(at);
            }
            if self.progress(pig) != Some(Progress::Running) {
                break;
            }
        }
        visited
    }
}

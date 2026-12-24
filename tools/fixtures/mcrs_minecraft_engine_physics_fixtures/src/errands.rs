use std::borrow::Cow;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_mob_ai::AiDriver;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_physics::mob_body;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::AiRules;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::PlayerRows;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::PathIntent;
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

#[derive(Clone, Debug)]
pub struct Errand {
    pub rules: AiRules,
    pub order: Option<PathOrder>,
    pub heard: Vec<Progress>,
}

impl MobAi for Errand {
    fn rules(&self) -> &AiRules {
        &self.rules
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        if self.heard.last() != Some(&turn.view.path) {
            self.heard.push(turn.view.path);
        }
        intents.path = self.order.take().map(PathIntent::Navigate);
    }
}

fn errand(entity_type: EntityType) -> Option<Errand> {
    (entity_type == EntityType::Pig).then(|| Errand {
        rules: AiRules {
            idle_reset_range: 0.0,
            path_costs: Cow::Borrowed(&[]),
        },
        order: None,
        heard: Vec::new(),
    })
}

pub struct Errands {
    pub scene: TestScene,
    pub blocks: TestBlocks,
    pub tick: i64,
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
        scene
            .app
            .add_plugins(MobAiPlugin::new(errand, PANIC_CAUSES))
            .insert_resource(AiDriver::new(errand));
        Self {
            scene,
            blocks: TestBlocks::new(),
            tick: 0,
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
        self.scene.spawn(
            EntityId(key),
            EntityUuid::from_u128(u128::from(key)),
            mob_body(Self::block(at).bottom_centre()),
            EntityType::Pig,
        )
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
        let Some(brain) = self.brain(pig) else {
            return;
        };
        brain.order = Some(PathOrder {
            target,
            reach,
            length: None,
            speed_modifier: 1.0,
        });
    }

    pub fn brain(&mut self, pig: Entity) -> Option<&mut Errand> {
        let world = self.scene.app.world_mut();
        let ai = world.get_mut::<MobAiState<Errand>>(pig);
        ai.map(|ai| &mut ai.into_inner().0)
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

    pub fn heard(&mut self, pig: Entity) -> Vec<Progress> {
        self.brain(pig)
            .map(|brain| brain.heard.clone())
            .unwrap_or_default()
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
            let heard = self.heard(pig);
            if heard.contains(&Progress::Running) && heard.last() != Some(&Progress::Running) {
                break;
            }
        }
        visited
    }
}

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::Has;
use bevy_ecs::query::QueryData;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_block_key::fluid_tag_keys::ENTITY_FLOATABLE;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_entity_motion::entity_dimensions;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_attributes::attribute_value;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::AngryAt;
use mcrs_minecraft_mob_ai::CombatFacts;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::FluidContact;
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AiFloatableFluids {
    pub(crate) water: bool,
}

pub(crate) fn set_floatable_fluids(
    registries: Res<CurrentRegistries>,
    mut floatable: ResMut<AiFloatableFluids>,
) {
    let water = registries.tags::<Fluid>().is_some_and(|tags| {
        tags.id(ENTITY_FLOATABLE)
            .is_some_and(|tag| tags.contains(tag, Fluid::Water.id()))
    });
    floatable.set_if_neq(AiFloatableFluids { water });
}

#[derive(QueryData)]
pub(crate) struct Senses {
    key: &'static EntityUuid,
    kind: &'static EntityType,
    attributes: Option<&'static Attributes>,
    transform: &'static Transform,
    on_ground: &'static OnGround,
    fluid: &'static FluidContact,
    no_ai: Option<&'static NoAi>,
    pub(crate) age: &'static Age,
    dying: Has<Dying>,
    held: Has<MotionHold>,
    hits: Option<&'static HitRecord>,
    hurt_by: Option<&'static HurtBy>,
    attack_target: &'static AttackTarget,
    anger: Option<&'static Anger>,
    malus: Option<&'static MalusTable>,
}

pub(crate) struct Sensed<'a> {
    pub(crate) key: EntityUuid,
    pub(crate) eye_height: f32,
    width: f32,
    height: f32,
    pub(crate) position: DVec3,
    pub(crate) on_ground: bool,
    pub(crate) fluid: FluidContact,
    pub(crate) in_floatable_water: bool,
    pub(crate) alive: bool,
    pub(crate) held: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
    pub(crate) malus: Option<&'a MalusTable>,
}

impl SensesItem<'_, '_> {
    pub(crate) fn sensed(&self, floatable: AiFloatableFluids) -> Option<Sensed<'_>> {
        let size = entity_dimensions(*self.kind, self.attributes)?;
        Some(Sensed {
            key: *self.key,
            eye_height: size.eye_height,
            width: size.width,
            height: size.height,
            position: self.transform.translation,
            on_ground: self.on_ground.0,
            fluid: *self.fluid,
            in_floatable_water: floatable.water && self.fluid.in_water(),
            alive: !self.dying,
            held: self.held || self.no_ai == Some(&NoAi(true)),
            hits: self.hits.map(HitRecord::state),
            malus: self.malus,
        })
    }

    pub(crate) fn combat_facts(
        &self,
        sensed: &Sensed<'_>,
        difficulty: Difficulty,
        universal_anger: bool,
        game_time: u64,
    ) -> CombatFacts {
        CombatFacts {
            bounds: Aabb::of_entity(sensed.position, sensed.width, sensed.height),
            follow_range: attribute_value(self.attributes, Attribute::FollowRange),
            difficulty,
            attack_target: self.attack_target.get(),
            hurt_by: self.hurt_by.copied(),
            angry_at: self.anger.map_or(AngryAt::Nobody, |anger| {
                anger.angry_at(universal_anger, game_time)
            }),
            universal_anger,
        }
    }
}

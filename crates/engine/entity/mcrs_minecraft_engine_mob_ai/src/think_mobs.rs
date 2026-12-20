use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Has;
use bevy_ecs::prelude::With;
use bevy_ecs::prelude::Without;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::Single;
use bevy_ecs::world::Mut;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_damage::HitRecord;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_entity_motion::takes_step;
use mcrs_minecraft_engine_entity_motion::{Body, Gait, Orientation};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_ai::is_full_evaluation;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_random::WorldSeed;

use crate::BlockGoalWorld;
use crate::MobAiState;
use crate::ai_memory::AiMemory;
use crate::ai_memory::AiStep;
use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_players::AiPlayers;
use crate::ai_players::Players;
use crate::sensed::Sensed;
use crate::sight_blocks::SightBlocks;

type Thinkers<'w, 's, A> = Query<
    'w,
    's,
    (
        (&'static MotionId, &'static EntityType),
        (
            &'static EntityUuid,
            &'static Body,
            &'static Orientation,
            &'static Age,
            Has<Gait>,
        ),
        Option<&'static Attributes>,
        Has<Dying>,
        Option<&'static HitRecord>,
        Has<MotionHold>,
        &'static mut AiMemory,
        &'static mut Steering,
        &'static mut MobAiState<A>,
    ),
>;

type Thinker<'a, A> = (
    (&'a MotionId, &'a EntityType),
    (&'a EntityUuid, &'a Body, &'a Orientation, &'a Age, bool),
    Option<&'a Attributes>,
    bool,
    Option<&'a HitRecord>,
    bool,
    Mut<'a, AiMemory>,
    Mut<'a, Steering>,
    Mut<'a, MobAiState<A>>,
);

struct ThinkPass<'a, A: 'static> {
    tick: u64,
    seed: WorldSeed,
    players: AiPlayers<'a, 'a, 'a>,
    world: BlockGoalWorld<'a, DimensionView<'a>>,
    sections: SightBlocks<'a, DimensionView<'a>>,
    panic_causes: &'a AiPanicCauses<A>,
}

pub(crate) fn decay_steering(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    mut mobs: Query<(&Body, Has<MotionHold>, &mut Steering), (With<Mob>, Without<Dying>)>,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let sections = SightBlocks(&blocks);
    mobs.par_iter_mut().for_each(|(body, held, mut steering)| {
        if takes_step(&sections, body.state().position, held) {
            let mut next = *steering;
            next.decay();
            steering.set_if_neq(next);
        }
    });
}

pub(crate) fn think_mobs<A>(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    time: Res<GameTime>,
    seed: Res<WorldSeed>,
    tables: Res<PhysicsTables>,
    players: Players,
    panic_causes: Res<AiPanicCauses<A>>,
    mut thinkers: Thinkers<A>,
    mut last_pass: Local<Option<u64>>,
) where
    A: MobAi + Send + Sync + 'static,
{
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let Ok(now) = u64::try_from(time.0) else {
        tracing::error!(
            game_time = time.0,
            "the mob AI stops: the game time is negative"
        );
        return;
    };
    if last_pass.is_some_and(|last| last >= now) {
        tracing::error!(
            game_time = now,
            "the mob AI skips a pass: the game time did not advance since its last pass"
        );
        return;
    }
    *last_pass = Some(now);
    let pass = ThinkPass {
        tick: now,
        seed: *seed,
        players: AiPlayers(&players),
        world: BlockGoalWorld::new(&blocks, tables.collision()),
        sections: SightBlocks(&blocks),
        panic_causes: &panic_causes,
    };
    thinkers
        .par_iter_mut()
        .for_each(|thinker| pass.think(thinker));
}

impl<A> ThinkPass<'_, A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn think(&self, thinker: Thinker<'_, A>) {
        let (
            (id, &entity_type),
            (key, moved, orientation, age, living),
            attributes,
            dying,
            hits,
            held,
            body,
            mut steering,
            mob_ai,
        ) = thinker;
        let Some(kind) = EntityTypeData::of(entity_type) else {
            return;
        };
        let sensed = Sensed {
            id: id.0,
            key: *key,
            kind,
            body: moved.state(),
            orientation: orientation.state(),
            living,
            attributes: attributes.map(Attributes::instances),
            dying,
            hits: hits.map(HitRecord::state),
        };
        let step = if takes_step(&self.sections, moved.state().position, held) {
            AiStep::Run {
                tick_count: u64::from(age.get()).saturating_add(1),
            }
        } else {
            AiStep::Skip
        };
        let memory = body.into_inner();
        let mob_ai = &mut mob_ai.into_inner().0;
        let observed = memory.observe(
            self.panic_causes,
            &self.players,
            mob_ai.rules(),
            step,
            sensed,
        );
        if let AiStep::Run { tick_count } = observed.step
            && is_full_evaluation(tick_count, key.phase_offset())
        {
            let turn = Turn {
                tick: self.tick,
                tick_count,
                seed: self.seed,
                view: &observed.view,
                players: &self.players,
                world: &self.world,
            };
            let mut intents = Intents::default();
            mob_ai.evaluate(&turn, &mut intents);
            memory.apply(&intents, sensed.body);
        }
        if matches!(observed.step, AiStep::Run { .. }) {
            let mut next = *steering;
            memory.steer(&self.world, self.tick, sensed, &mut next);
            steering.set_if_neq(next);
        }
    }
}

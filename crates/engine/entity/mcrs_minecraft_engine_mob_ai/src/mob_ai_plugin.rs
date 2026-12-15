use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::EntityWorldMut;
use core::marker::PhantomData;
use core::num::NonZeroU8;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_tick::GameTickSystems;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_tick::tick_runs_normally;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_mob_ai::Cadence;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;

use crate::AiBody;
use crate::AiCadence;
use crate::AiDriver;
use crate::AiWake;
use crate::BlockGoalWorld;
use crate::MobAiState;
use crate::PathWake;
use crate::PendingIntents;
use crate::ai_panic_causes::AiPanicCauses;
use crate::ai_window::AiWindow;
use crate::player_table::AiPlayers;
use crate::player_table::rebuild_players;
use crate::think_mobs::think_mobs;

#[derive(Clone, Copy, Debug)]
pub struct MobAiPlugin<A> {
    pub max_lag: u8,
    pub ai_for: fn(&'static EntityTypeData) -> Option<A>,
    pub panic_causes: TagKey<'static, DamageType>,
}

impl<A> MobAiPlugin<A> {
    pub const DEFAULT_MAX_LAG: NonZeroU8 = match NonZeroU8::new(2) {
        Some(lag) => lag,
        None => NonZeroU8::MIN,
    };

    #[must_use]
    pub fn new(
        ai_for: fn(&'static EntityTypeData) -> Option<A>,
        panic_causes: TagKey<'static, DamageType>,
    ) -> Self {
        Self {
            max_lag: Self::DEFAULT_MAX_LAG.get(),
            ai_for,
            panic_causes,
        }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobAiSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ThinkSlot(u32);

#[derive(Resource, Default, PartialEq)]
struct AiSlots(u32);

#[derive(Resource)]
struct AiSlot<A> {
    slot: u32,
    ai: PhantomData<fn() -> A>,
}

#[derive(Component)]
struct MindSlot {
    slot: u32,
    release: fn(&mut EntityWorldMut),
}

fn release_mind<A: Send + Sync + 'static>(mob: &mut EntityWorldMut) {
    mob.remove::<(
        AiBody,
        MobAiState<A>,
        AiCadence,
        AiWake,
        PendingIntents,
        MindSlot,
    )>();
}

struct AiPlayersPlugin;

impl Plugin for AiPlayersPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            FixedUpdate,
            MobAiSet
                .after(TickSet::ClientInput)
                .after(DamageSet::PacketReport)
                .before(TickSet::Simulate)
                .run_if(resource_exists::<PhysicsTables>)
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.init_resource::<AiPlayers>();
        app.add_systems(FixedUpdate, rebuild_players.in_set(MobAiSet));
    }
}

impl<A> Plugin for MobAiPlugin<A>
where
    A: for<'a, 'w> MobAi<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AiPlayersPlugin>() {
            app.add_plugins(AiPlayersPlugin);
        }
        let mut slots = app.world_mut().get_resource_or_init::<AiSlots>();
        let slot = slots.0;
        let Some(next) = slot.checked_add(1) else {
            tracing::error!("the mob AI plugin is skipped: too many AI plugins");
            return;
        };
        slots.set_if_neq(AiSlots(next));
        app.insert_resource(AiSlot::<A> {
            slot,
            ai: PhantomData,
        });
        app.init_resource::<AiPanicCauses<A>>();
        app.init_resource::<AiWindow<A>>();
        app.add_observer(admit_ai::<A>);
        app.add_systems(
            FixedUpdate,
            (
                set_panic_causes::<A>(self.panic_causes)
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .after(TickSet::ClientInput)
                    .before(MobAiSet),
                admit_awaiting::<A>
                    .run_if(any_with_component::<AwaitingAi<A>>)
                    .run_if(resource_exists::<AiDriver<A>>)
                    .run_if(resource_exists::<GameTime>)
                    .in_set(MobAiSet)
                    .in_set(ThinkSlot(slot))
                    .before(think_mobs::<A>),
                think_mobs::<A>
                    .in_set(MobAiSet)
                    .in_set(ThinkSlot(slot))
                    .after(rebuild_players)
                    .run_if(resource_exists::<AiDriver<A>>)
                    .run_if(resource_exists::<GameTime>),
            ),
        );
        if let Some(previous) = slot.checked_sub(1) {
            app.configure_sets(FixedUpdate, ThinkSlot(slot).after(ThinkSlot(previous)));
        }
    }

    fn finish(&self, app: &mut App) {
        let seed = WorldSeed(
            app.world()
                .get_resource::<WorldSeed>()
                .map_or(0, |seed| seed.0),
        );
        let max_lag = NonZeroU8::new(self.max_lag).unwrap_or_else(|| {
            tracing::error!(
                default = Self::DEFAULT_MAX_LAG.get(),
                "max_lag must be 1 or more; the AI keeps its default"
            );
            Self::DEFAULT_MAX_LAG
        });
        app.insert_resource(AiDriver::new(seed, max_lag, self.ai_for));
    }
}

#[derive(Component)]
struct AwaitingAi<A> {
    ai: PhantomData<fn() -> A>,
}

fn admit_ai<A>(
    add: On<Add<Mob>>,
    mobs: Query<(&Mob, &MotionState)>,
    ai: Option<Res<AiDriver<A>>>,
    slot: Option<Res<AiSlot<A>>>,
    time: Option<Res<GameTime>>,
    mut commands: Commands,
) where
    A: for<'a, 'w> MobAi<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    let entity = add.event().entity;
    let (Some(ai), Some(slot), Some(time), Ok((mob, state))) = (ai, slot, time, mobs.get(entity))
    else {
        return;
    };
    admit(entity, mob, state, &ai, &slot, time.0, commands.reborrow());
}

fn admit_awaiting<A>(
    awaiting: Query<Entity, With<AwaitingAi<A>>>,
    mobs: Query<(&Mob, &MotionState)>,
    ai: Res<AiDriver<A>>,
    slot: Res<AiSlot<A>>,
    time: Res<GameTime>,
    mut commands: Commands,
) where
    A: for<'a, 'w> MobAi<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    if time.0 < 0 {
        return;
    }
    for entity in &awaiting {
        commands.entity(entity).remove::<AwaitingAi<A>>();
        if let Ok((mob, state)) = mobs.get(entity) {
            admit(entity, mob, state, &ai, &slot, time.0, commands.reborrow());
        }
    }
}

fn admit<A>(
    entity: Entity,
    mob: &Mob,
    state: &MotionState,
    ai: &AiDriver<A>,
    slot: &AiSlot<A>,
    game_time: i64,
    mut commands: Commands,
) where
    A: for<'a, 'w> MobAi<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    if mob.looks.no_ai {
        return;
    }
    let Some(mob_ai) = ai.ai_for(mob.kind) else {
        return;
    };
    let rules = MobAi::<BlockGoalWorld<'_, DimensionView<'_>>>::rules(&mob_ai);
    let Some(ai_body) = AiBody::new(mob.kind, rules) else {
        return;
    };
    let Ok(now) = u64::try_from(game_time) else {
        commands
            .entity(entity)
            .insert(AwaitingAi::<A> { ai: PhantomData });
        return;
    };
    let Some(first_tick) = ai.first_tick(now) else {
        tracing::error!(
            game_time = now,
            "a mob gets no AI: the game time is out of the range of the AI ticks"
        );
        return;
    };
    let cadence = Cadence::new(first_tick, state.0.phase);
    let bundle = (
        ai_body,
        MobAiState(mob_ai),
        AiCadence(cadence),
        AiWake {
            tick: cadence.next_evaluation(0),
            path: PathWake::Quiet,
        },
        PendingIntents(None),
        MindSlot {
            slot: slot.slot,
            release: release_mind::<A>,
        },
    );
    let slot = slot.slot;
    commands
        .entity(entity)
        .queue(move |mut mob: EntityWorldMut| {
            let held = mob.get::<MindSlot>().map(|held| (held.slot, held.release));
            match held {
                Some((held, _)) if held <= slot => return,
                Some((_, release)) => release(&mut mob),
                None => {}
            }
            mob.insert(bundle);
        });
}

fn set_panic_causes<A: Send + Sync + 'static>(
    panic_causes: TagKey<'static, DamageType>,
) -> impl FnMut(Res<CurrentRegistries>, ResMut<AiPanicCauses<A>>) {
    move |registries, mut causes| {
        *causes = AiPanicCauses::in_registries(&registries, panic_causes);
    }
}

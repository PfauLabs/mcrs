use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_brain::Cadence;
use mcrs_minecraft_brain::MobBrain;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_section::DimensionView;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;
use core::marker::PhantomData;
use core::num::NonZeroU8;

use crate::BlockGoalWorld;
use crate::BrainCadence;
use crate::BrainState;
use crate::BrainWake;
use crate::MobAi;
use crate::MobMind;
use crate::PendingIntents;
use crate::ai_window::AiWindow;
use crate::brain_panic_causes::BrainPanicCauses;
use crate::player_table::BrainPlayers;
use crate::player_table::rebuild_players;
use crate::think_mobs::think_mobs;

#[derive(Clone, Copy, Debug)]
pub struct MobBrainPlugin<B> {
    pub max_lag: u8,
    pub brain_for: fn(&'static EntityTypeData) -> Option<B>,
    pub panic_causes: TagKey<'static, DamageType>,
}

impl<B> MobBrainPlugin<B> {
    pub const DEFAULT_MAX_LAG: NonZeroU8 = match NonZeroU8::new(2) {
        Some(lag) => lag,
        None => NonZeroU8::MIN,
    };

    #[must_use]
    pub fn new(
        brain_for: fn(&'static EntityTypeData) -> Option<B>,
        panic_causes: TagKey<'static, DamageType>,
    ) -> Self {
        Self {
            max_lag: Self::DEFAULT_MAX_LAG.get(),
            brain_for,
            panic_causes,
        }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobBrainSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ThinkSlot(u32);

#[derive(Resource, Default, PartialEq)]
struct BrainSlots(u32);

#[derive(Resource)]
struct BrainSlot<B> {
    slot: u32,
    brain: PhantomData<fn() -> B>,
}

#[derive(Component)]
struct MindSlot {
    slot: u32,
    release: fn(&mut EntityWorldMut),
}

fn release_mind<B: Send + Sync + 'static>(mob: &mut EntityWorldMut) {
    mob.remove::<(
        BrainState,
        MobMind<B>,
        BrainCadence,
        BrainWake,
        PendingIntents,
        MindSlot,
    )>();
}

struct BrainPlayersPlugin;

impl Plugin for BrainPlayersPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            FixedUpdate,
            MobBrainSet
                .after(TickSet::ClientInput)
                .after(DamageSet::PacketReport)
                .before(TickSet::Simulate)
                .run_if(resource_exists::<PhysicsTables>),
        );
        app.init_resource::<BrainPlayers>();
        app.add_systems(FixedUpdate, rebuild_players.in_set(MobBrainSet));
    }
}

impl<B> Plugin for MobBrainPlugin<B>
where
    B: for<'a, 'w> MobBrain<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<BrainPlayersPlugin>() {
            app.add_plugins(BrainPlayersPlugin);
        }
        let mut slots = app.world_mut().get_resource_or_init::<BrainSlots>();
        let slot = slots.0;
        let Some(next) = slot.checked_add(1) else {
            tracing::error!("the mob AI plugin is skipped: too many brain plugins");
            return;
        };
        slots.set_if_neq(BrainSlots(next));
        app.insert_resource(BrainSlot::<B> {
            slot,
            brain: PhantomData,
        });
        app.init_resource::<BrainPanicCauses<B>>();
        app.init_resource::<AiWindow<B>>();
        app.add_observer(admit_brain::<B>);
        app.add_systems(
            FixedUpdate,
            (
                set_panic_causes::<B>(self.panic_causes)
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .after(TickSet::ClientInput)
                    .before(MobBrainSet),
                think_mobs::<B>
                    .in_set(MobBrainSet)
                    .in_set(ThinkSlot(slot))
                    .after(rebuild_players)
                    .run_if(resource_exists::<MobAi<B>>),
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
        app.insert_resource(MobAi::new(seed, max_lag, self.brain_for));
    }
}

fn admit_brain<B>(
    add: On<Add<Mob>>,
    mobs: Query<(&Mob, &MotionState)>,
    ai: Option<Res<MobAi<B>>>,
    slot: Option<Res<BrainSlot<B>>>,
    mut commands: Commands,
) where
    B: for<'a, 'w> MobBrain<BlockGoalWorld<'a, DimensionView<'w>>> + Send + Sync + 'static,
{
    let entity = add.event().entity;
    let (Some(ai), Some(slot), Ok((mob, state))) = (ai, slot, mobs.get(entity)) else {
        return;
    };
    if mob.looks.no_ai {
        return;
    }
    let Some(brain) = ai.brain_for(mob.kind) else {
        return;
    };
    let rules = MobBrain::<BlockGoalWorld<'_, DimensionView<'_>>>::rules(&brain);
    let Some(brain_state) = BrainState::new(mob.kind, rules) else {
        return;
    };
    let Some(first_tick) = ai.next_tick() else {
        tracing::error!("a mob gets no brain: the AI tick counter is at the maximum");
        return;
    };
    let cadence = Cadence::new(first_tick, state.0.phase);
    let bundle = (
        brain_state,
        MobMind(brain),
        BrainCadence(cadence),
        BrainWake {
            tick: cadence.next_evaluation(0),
            ended_path: None,
        },
        PendingIntents(None),
        MindSlot {
            slot: slot.slot,
            release: release_mind::<B>,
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

fn set_panic_causes<B: Send + Sync + 'static>(
    panic_causes: TagKey<'static, DamageType>,
) -> impl FnMut(Res<CurrentRegistries>, ResMut<BrainPanicCauses<B>>) {
    move |registries, mut causes| {
        *causes = BrainPanicCauses::in_registries(&registries, panic_causes);
    }
}

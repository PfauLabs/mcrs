use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::EntityWorldMut;
use core::marker::PhantomData;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_tick::GameTickSystems;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_tick::tick_runs_normally;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_kind::HeadLimits;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_minecraft_pathfind::PathTypeTable;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;

use crate::AiDriver;
use crate::MobAiState;
use crate::PathBudget;
use crate::ai_memory::AiMemory;
use crate::ai_panic_causes::AiPanicCauses;
use crate::path_types::build_path_types;
use crate::search_paths::search_paths;
use crate::search_queue::SearchQueue;
use crate::search_queue::searches_wait;
use crate::shape_changes::ShapeChanges;
use crate::shape_changes::collect_shape_changes;
use crate::shape_changes::forget_shape_changes;
use crate::shape_changes::shapes_changed;
use crate::think_mobs::decay_steering;
use crate::think_mobs::think_mobs;

#[derive(Clone, Copy, Debug)]
pub struct MobAiPlugin<A> {
    pub ai_for: fn(EntityType) -> Option<A>,
    pub panic_causes: TagKey<'static, DamageType>,
}

impl<A> MobAiPlugin<A> {
    #[must_use]
    pub fn new(
        ai_for: fn(EntityType) -> Option<A>,
        panic_causes: TagKey<'static, DamageType>,
    ) -> Self {
        Self {
            ai_for,
            panic_causes,
        }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobAiSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ThinkSet;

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
    mob.remove::<(AiMemory, MobAiState<A>, MindSlot)>();
}

struct MobAiSetPlugin;

impl Plugin for MobAiSetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldSeed>();
        app.init_resource::<PathBudget>();
        app.init_resource::<SearchQueue>();
        app.init_resource::<ShapeChanges>();
        app.add_message::<BlockPlaced>();
        app.configure_sets(
            FixedUpdate,
            MobAiSet
                .after(TickSet::ClientInput)
                .after(DamageSet::Count)
                .before(TickSet::Simulate)
                .run_if(resource_exists::<Baked<Tables>>)
                .run_if(resource_exists::<PathTypeTable>)
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        )
        .configure_sets(FixedUpdate, ThinkSet.in_set(MobAiSet).after(decay_steering))
        .add_systems(
            FixedUpdate,
            (
                build_path_types
                    .run_if(resource_exists_and_changed::<Baked<Tables>>)
                    .after(TickSet::ClientInput)
                    .before(MobAiSet),
                collect_shape_changes
                    .run_if(on_message::<BlockPlaced>)
                    .in_set(TickSet::DomainInput),
                decay_steering.in_set(MobAiSet),
                search_paths
                    .run_if(searches_wait)
                    .in_set(MobAiSet)
                    .after(ThinkSet),
                forget_shape_changes
                    .run_if(shapes_changed)
                    .in_set(MobAiSet)
                    .after(ThinkSet),
            ),
        );
    }
}

impl<A> Plugin for MobAiPlugin<A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MobAiSetPlugin>() {
            app.add_plugins(MobAiSetPlugin);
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
        app.add_observer(admit_ai::<A>);
        app.add_systems(
            FixedUpdate,
            (
                set_panic_causes::<A>(self.panic_causes)
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .after(TickSet::ClientInput)
                    .before(MobAiSet),
                think_mobs::<A>
                    .in_set(ThinkSet)
                    .in_set(ThinkSlot(slot))
                    .run_if(resource_exists::<AiDriver<A>>)
                    .run_if(resource_exists::<GameTime>),
            ),
        );
        if let Some(previous) = slot.checked_sub(1) {
            app.configure_sets(FixedUpdate, ThinkSlot(slot).after(ThinkSlot(previous)));
        }
    }

    fn finish(&self, app: &mut App) {
        app.insert_resource(AiDriver::new(self.ai_for));
    }
}

fn admit_ai<A>(
    add: On<Add<Mob>>,
    mobs: Query<(&Travel, &EntityType), (With<Mob>, With<HeadLimits>)>,
    ai: Option<Res<AiDriver<A>>>,
    slot: Option<Res<AiSlot<A>>>,
    mut commands: Commands,
) where
    A: MobAi + Send + Sync + 'static,
{
    let entity = add.event().entity;
    let (Some(ai), Some(slot), Ok((travel, &entity_type))) = (ai, slot, mobs.get(entity)) else {
        return;
    };
    if travel.state() == TravelState::Closed {
        return;
    }
    let Some(mob_ai) = ai.ai_for(entity_type) else {
        return;
    };
    let bundle = (
        AiMemory::default(),
        MobAiState(mob_ai),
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
            let wanted = mob
                .get::<Orientation>()
                .map(|orientation| WantedRotation::from(*orientation.state()))
                .unwrap_or_default();
            mob.insert(bundle).insert_if_new(Steering {
                wanted,
                ..Steering::default()
            });
        });
}

fn set_panic_causes<A: Send + Sync + 'static>(
    panic_causes: TagKey<'static, DamageType>,
) -> impl FnMut(Res<CurrentRegistries>, ResMut<AiPanicCauses<A>>) {
    move |registries, mut causes| {
        *causes = AiPanicCauses::in_registries(&registries, panic_causes);
    }
}

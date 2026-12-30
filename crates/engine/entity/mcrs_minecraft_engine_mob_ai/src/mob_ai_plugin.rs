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
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_health::HealthSet;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_navigation::MobNavigationPlugin;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_player_state::PlayerMotionSet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_pathfind::MalusTable;
use mcrs_minecraft_pathfind::PathFlags;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;
use std::any::type_name;
use std::marker::PhantomData;

use crate::MobAiState;
use crate::ai_memory::end_orders;
use crate::ai_memory::forget_orders;
use crate::ai_tags::AiFloatableFluid;
use crate::ai_tags::AiPanicCauses;
use crate::ai_tags::set_floatable_fluid;
use crate::alert_mobs::TargetAlert;
use crate::alert_mobs::alert_mobs;
use crate::anger_mobs::UniversalAngerSpread;
use crate::anger_mobs::drop_lost_targets;
use crate::anger_mobs::spread_universal_anger;
use crate::anger_mobs::update_anger;
use crate::mind_commands::MindCommandsExt;
use crate::mind_commands::RunsMind;
use crate::think_mobs::think_mobs;

#[derive(Clone, Copy, Debug)]
pub struct MobAiPlugin<A> {
    mind: PhantomData<fn() -> A>,
}

impl<A> Default for MobAiPlugin<A> {
    fn default() -> Self {
        Self { mind: PhantomData }
    }
}

#[derive(Debug)]
pub struct KindMindPlugin<K, A> {
    mind: fn() -> A,
    path_costs: fn() -> MalusTable,
    path_flags: PathFlags,
    kind: PhantomData<fn() -> K>,
}

impl<K, A> KindMindPlugin<K, A> {
    #[must_use]
    pub fn new(mind: fn() -> A, path_costs: fn() -> MalusTable) -> Self {
        Self {
            mind,
            path_costs,
            path_flags: PathFlags::default(),
            kind: PhantomData,
        }
    }

    #[must_use]
    pub fn with_path_flags(mut self, path_flags: PathFlags) -> Self {
        self.path_flags = path_flags;
        self
    }
}

impl<K, A> Plugin for KindMindPlugin<K, A>
where
    K: Component,
    A: MobAi + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(KindMindDimensionPlugin::<K, A> {
            mind: self.mind,
            path_costs: self.path_costs,
            path_flags: self.path_flags,
            kind: PhantomData,
        });
    }

    fn name(&self) -> &str {
        type_name::<KindMindPlugin<K, ()>>()
    }
}

pub(crate) struct KindMindDimensionPlugin<K, A> {
    mind: fn() -> A,
    path_costs: fn() -> MalusTable,
    path_flags: PathFlags,
    kind: PhantomData<fn() -> K>,
}

impl<K, A> Clone for KindMindDimensionPlugin<K, A> {
    fn clone(&self) -> Self {
        Self {
            mind: self.mind,
            path_costs: self.path_costs,
            path_flags: self.path_flags,
            kind: PhantomData,
        }
    }
}

impl<K, A> Plugin for KindMindDimensionPlugin<K, A>
where
    K: Component,
    A: MobAi + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        app.add_plugins(MobAiPlugin::<A>::default());
        app.add_observer(give_kind_mind::<K, A>(self.mind));
        app.add_observer(give_kind_paths::<K>(self.path_costs, self.path_flags));
    }
}

fn give_kind_mind<K: Component, A: MobAi + Send + Sync + 'static>(
    mind: fn() -> A,
) -> impl FnMut(On<Add<(Mob, K)>>, Query<(), (With<Mob>, With<K>)>, Commands) {
    move |add, mobs, mut commands| {
        let mob = add.event().entity;
        if mobs.contains(mob) {
            commands.entity(mob).set_default_mind(mind());
        }
    }
}

fn give_kind_paths<K: Component>(
    path_costs: fn() -> MalusTable,
    path_flags: PathFlags,
) -> impl FnMut(On<Add<Navigation>>, Query<(), With<K>>, Commands) {
    move |add, mobs, mut commands| {
        let mob = add.event().entity;
        if mobs.contains(mob) {
            commands
                .entity(mob)
                .insert_if_new((path_costs(), path_flags));
        }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ThinkSlot(u32);

#[derive(Resource, Default, PartialEq)]
struct AiSlots(u32);

impl<A> Plugin for MobAiPlugin<A>
where
    A: MobAi + Send + Sync + 'static,
{
    fn is_unique(&self) -> bool {
        false
    }

    fn build(&self, app: &mut App) {
        if app.world().contains_resource::<RunsMind<A>>() {
            return;
        }
        if !app.is_plugin_added::<MobNavigationPlugin>() {
            app.add_plugins(MobNavigationPlugin);
        }
        app.init_resource::<WorldSeed>();
        app.init_resource::<GameRules>();
        let mut slots = app.world_mut().get_resource_or_init::<AiSlots>();
        let slot = slots.0;
        let Some(next) = slot.checked_add(1) else {
            tracing::error!("the mob AI plugin is skipped: too many AI plugins");
            return;
        };
        slots.set_if_neq(AiSlots(next));
        app.insert_resource(RunsMind::<A>(PhantomData));
        app.init_resource::<AiPanicCauses<A>>();
        if slot == 0 {
            app.init_resource::<AiFloatableFluid>();
            app.add_systems(
                FixedUpdate,
                set_floatable_fluid
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .after(TickSet::ClientInput)
                    .before(MobSet::Think),
            );
            app.add_observer(forget_orders);
            app.add_observer(end_orders);
            app.add_message::<TargetAlert>();
            app.add_message::<UniversalAngerSpread>();
            app.add_systems(
                FixedUpdate,
                (
                    (
                        alert_mobs.run_if(on_message::<TargetAlert>),
                        spread_universal_anger.run_if(on_message::<UniversalAngerSpread>),
                    )
                        .chain_ignore_deferred()
                        .in_set(MobSet::Alert),
                    (
                        update_anger.run_if(
                            any_with_component::<Anger>.and_then(resource_exists::<GameTime>),
                        ),
                        drop_lost_targets,
                    )
                        .chain_ignore_deferred()
                        .after(MotionPass)
                        .after_ignore_deferred(HealthSet::Requests)
                        .after_ignore_deferred(PlayerMotionSet::Requests)
                        .in_set(TickSet::WorldWrite),
                ),
            );
        }
        if let Some(panic_causes) = A::PANIC_CAUSES {
            app.add_systems(
                FixedUpdate,
                set_panic_causes::<A>(panic_causes)
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .in_set(TickSet::Decide)
                    .before(MobSet::Think),
            );
        }
        app.add_systems(
            FixedUpdate,
            think_mobs::<A>
                .in_set(MobSet::Think)
                .in_set(ThinkSlot(slot))
                .run_if(any_with_component::<MobAiState<A>>.and_then(resource_exists::<GameTime>)),
        );
        if let Some(previous) = slot.checked_sub(1) {
            app.configure_sets(
                FixedUpdate,
                ThinkSlot(slot).after_ignore_deferred(ThinkSlot(previous)),
            );
        }
    }
}

fn set_panic_causes<A: Send + Sync + 'static>(
    panic_causes: TagKey<'static, DamageType>,
) -> impl FnMut(Res<CurrentRegistries>, ResMut<AiPanicCauses<A>>) {
    move |registries, mut causes| {
        *causes = AiPanicCauses::in_registries(&registries, panic_causes);
    }
}

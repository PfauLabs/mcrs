use bevy::ecs::schedule::SystemCondition;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuLimits;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_entity::{ClientEntityMotion, VelocityApproach};
use mcrs_minecraft_client_session::{SessionSet, session_boundary};
use mcrs_minecraft_engine_entity::Velocity;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_animation::PropertyDeclarations;
use mcrs_minecraft_entity_render::EntityRenderPlugin;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_view::{EntityAssets, EntityViewPlugin, entity_passes};
use mcrs_minecraft_entity_visual::{ClientEntity, ClientEntityTick, Living};
use mcrs_minecraft_entity_visual_frame::{EntityLightSystems, TickVelocity};
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_set::active_resource_set::ActiveResourceSet;

use crate::entity_light::{resample_relit_entities, write_entity_light};
use crate::sleeping_beds::{BedFacings, add_sleeping_bed, build_bed_facings, find_sleeping_beds};

pub struct ClientEntityRenderPlugin;

impl Plugin for ClientEntityRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EntityViewPlugin,
            EntityRenderPlugin,
            crate::player_skins::PlayerSkinsPlugin,
            crate::local_player_avatar::LocalPlayerAvatarPlugin,
        ))
        .add_systems(
            Update,
            (
                clear_entity_assets
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
                (
                    start_build
                        .run_if(
                            resource_exists_and_changed::<CurrentRegistries>
                                .or_eager(resource_added::<ActiveResourceSet>),
                        )
                        .run_if(resource_exists::<CurrentRegistries>)
                        .run_if(resource_exists::<ActiveResourceSet>)
                        .run_if(entity_passes),
                    finish_build
                        .run_if(resource_exists::<EntityAssetsBuild>)
                        .run_if(resource_exists::<CurrentRegistries>),
                )
                    .chain()
                    .after(SessionSet::Clear),
            ),
        )
        .configure_sets(PostUpdate, EntityLightSystems.after(ClientEntityMotion))
        .add_systems(
            FixedUpdate,
            (
                advance_tick_velocities.after(ClientEntityMotion),
                build_bed_facings.run_if(
                    resource_exists::<Blocks>
                        .and_then(resource_exists_and_changed::<CurrentRegistries>),
                ),
                find_sleeping_beds
                    .after(ClientEntityTick)
                    .run_if(resource_exists::<ColumnStore>)
                    .run_if(resource_exists::<BedFacings>),
            ),
        )
        .add_systems(
            PostUpdate,
            (
                write_entity_light,
                resample_relit_entities.run_if(resource_exists::<Messages<ColumnChange>>),
            )
                .chain()
                .in_set(EntityLightSystems)
                .run_if(resource_exists::<ColumnStore>),
        )
        .add_observer(add_tick_velocity)
        .add_observer(add_sleeping_bed);
    }
}

#[derive(Resource)]
struct EntityAssetsBuild(Task<EntityAssets>);

fn clear_entity_assets(mut commands: Commands) {
    commands.remove_resource::<EntityAssetsBuild>();
    commands.remove_resource::<EntityAssets>();
}

fn start_build(
    mut commands: Commands,
    resources: Res<ActiveResourceSet>,
    registries: Res<CurrentRegistries>,
    properties: Res<PropertyDeclarations>,
    device: Option<Res<RenderDevice>>,
    mut generation: Local<u32>,
) {
    let array_layers = device.map_or(WgpuLimits::default().max_texture_array_layers, |device| {
        device.limits().max_texture_array_layers
    });
    *generation = generation.wrapping_add(1);
    let generation = *generation;
    let resources = resources.clone();
    let registries = registries.clone();
    let properties = properties.clone();
    commands.insert_resource(EntityAssetsBuild(AsyncComputeTaskPool::get().spawn(
        async move {
            EntityAssets::build(
                &resources,
                &registries,
                &properties,
                array_layers,
                generation,
            )
        },
    )));
}

fn finish_build(mut build: ResMut<EntityAssetsBuild>, mut commands: Commands) {
    if let Some(assets) = check_ready(&mut build.0) {
        commands.remove_resource::<EntityAssetsBuild>();
        assets.log_built();
        commands.insert_resource(assets);
    }
}

fn add_tick_velocity(
    event: On<Add<VelocityApproach>>,
    entities: Query<(&ClientEntity, &Velocity)>,
    mut commands: Commands,
) {
    let Ok((client, velocity)) = entities.get(event.entity) else {
        return;
    };
    if client.kind == EntityType::Player {
        commands
            .entity(event.entity)
            .insert_if_new(TickVelocity::new(velocity.0));
    }
}

fn advance_tick_velocities(
    mut entities: Populated<
        (Ref<Age>, &Velocity, &mut TickVelocity),
        (With<Living>, With<VelocityApproach>),
    >,
) {
    for (age, velocity, mut tick_velocity) in &mut entities {
        if ticked(&age) {
            tick_velocity.advance(velocity.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::app::TaskPoolPlugin;
    use mcrs_minecraft_engine_entity_visual::CameraMode;
    use mcrs_minecraft_entity_view::EntityPasses;
    use mcrs_minecraft_registry_fixtures::{registries_declaring, test_registries};
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_molang::string_hash;

    use super::*;

    #[test]
    fn only_the_assets_of_the_last_registries_become_the_resource() {
        let mut app = App::new();
        app.add_plugins(TaskPoolPlugin::default())
            .init_resource::<Time<Fixed>>()
            .init_resource::<CameraMode>()
            .add_message::<ColumnChange>()
            .add_plugins(ClientEntityRenderPlugin)
            .insert_resource(EntityPasses(true))
            .insert_resource(ActiveResourceSet(ResourceSet::shared_corpus().unwrap()))
            .insert_resource(CurrentRegistries::new(registries_declaring(Vec::new())));
        app.update();
        while !app.world().resource::<EntityAssetsBuild>().0.is_finished() {
            std::thread::yield_now();
        }
        app.insert_resource(CurrentRegistries::new(test_registries().clone()));
        while !app.world().contains_resource::<EntityAssets>() {
            app.update();
        }
        let assets = app.world().resource::<EntityAssets>();
        let pig = assets.variant(EntityType::Pig, None);
        assert_eq!(
            pig.map(|variant| variant.adult.identifier),
            Some(string_hash("minecraft:temperate")),
            "the resource does not hold the pig variant of the last registries"
        );
        assert!(!app.world().contains_resource::<EntityAssetsBuild>());
    }
}

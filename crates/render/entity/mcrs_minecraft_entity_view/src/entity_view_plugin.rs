use bevy::prelude::*;
use mcrs_minecraft_entity_animation::PropertyDeclarations;
use mcrs_minecraft_entity_library::{CLIMATE_VARIANT, declare_host_properties};
use mcrs_minecraft_entity_visual::ClientEntityTick;
use mcrs_minecraft_entity_visual_frame::EntityLightSystems;
use mcrs_minecraft_server_ticking::{WorldTicks, WorldTicksPlugin};

use crate::entity_assets::EntityAssets;
use crate::figure_view::FigureView;
use crate::main_world::{
    EntityClock, EntityVm, add_animation, advance_clock, assign_slots, frame_clock, release_slot,
    update_animations, write_inputs, write_layers, write_ticks,
};
use crate::player_skin::{SkinSlots, assign_skins, release_skin};
use crate::slot_upload::{EntitySlotSystems, SlotArena};

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntityPasses(pub bool);

pub fn entity_passes(passes: Option<Res<EntityPasses>>) -> bool {
    passes.is_some_and(|passes| passes.0)
}

pub struct EntityViewPlugin;

impl Plugin for EntityViewPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<WorldTicksPlugin>() {
            app.add_plugins(WorldTicksPlugin);
        }
        let mut properties = app
            .world_mut()
            .get_resource_or_init::<PropertyDeclarations>();
        if let Err(error) = declare_host_properties(&mut properties) {
            warn!("{CLIMATE_VARIANT}: {error}");
        }
        app.init_resource::<SlotArena>()
            .init_resource::<EntityClock>()
            .init_resource::<EntityVm>()
            .init_resource::<SkinSlots>()
            .init_resource::<FigureView>()
            .add_systems(
                FixedUpdate,
                advance_clock.before(ClientEntityTick).in_set(WorldTicks),
            )
            .add_systems(
                PostUpdate,
                (
                    frame_clock,
                    assign_skins,
                    (
                        assign_slots,
                        update_animations,
                        write_layers,
                        write_ticks,
                        write_inputs,
                    )
                        .chain()
                        .run_if(resource_exists::<EntityAssets>),
                )
                    .chain()
                    .in_set(EntitySlotSystems),
            )
            .configure_sets(
                PostUpdate,
                EntitySlotSystems
                    .after(EntityLightSystems)
                    .run_if(entity_passes),
            )
            .add_observer(add_animation)
            .add_observer(release_slot)
            .add_observer(release_skin);
    }
}

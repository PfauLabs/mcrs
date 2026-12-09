use bevy::prelude::*;
use mcrs_minecraft_entity_visual::ClientEntityTick;
use mcrs_minecraft_entity_visual_frame::EntityLightSystems;

use crate::figure_view::FigureView;
use crate::main_world::{
    EntityClock, EntityVm, advance_clock, assign_slots, frame_clock, release_slot, server_ticks,
    write_inputs, write_layers, write_ticks,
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
        app.init_resource::<SlotArena>()
            .init_resource::<EntityClock>()
            .init_resource::<EntityVm>()
            .init_resource::<SkinSlots>()
            .init_resource::<FigureView>()
            .add_systems(
                FixedUpdate,
                advance_clock.before(ClientEntityTick).run_if(server_ticks),
            )
            .add_systems(
                PostUpdate,
                (
                    frame_clock,
                    assign_slots,
                    assign_skins,
                    write_ticks,
                    write_layers,
                    write_inputs,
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
            .add_observer(release_slot)
            .add_observer(release_skin);
    }
}

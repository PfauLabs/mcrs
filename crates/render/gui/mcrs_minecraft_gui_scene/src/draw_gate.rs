use bevy::prelude::*;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;

use crate::gui_layer::GuiLayer;
use crate::gui_size::GuiSize;

pub fn gui_frame_changed() -> impl SystemCondition<()> {
    resource_changed::<GuiSize>
        .or_else(resource_exists_and_changed::<GuiAtlasLayout>)
        .or_else(resource_exists_and_changed::<Font>)
}

pub fn layer_stale<Kind: Component>() -> impl SystemCondition<()> {
    any_match_filter::<Added<Kind>>
        .or_else(gui_frame_changed())
        .or_else(layer_due::<Kind>)
}

pub fn changed_or_removed<C: Component>() -> impl SystemCondition<()> {
    any_match_filter::<Changed<C>>.or_else(any_component_removed::<C>)
}

pub trait RedrawInputs {
    fn changed_or_removed() -> impl SystemCondition<()>;
}

macro_rules! redraw_inputs {
    ($first:ident $(, $rest:ident)*) => {
        impl<$first: Component $(, $rest: Component)*> RedrawInputs for ($first, $($rest,)*) {
            fn changed_or_removed() -> impl SystemCondition<()> {
                changed_or_removed::<$first>()$(.or_else(changed_or_removed::<$rest>()))*
            }
        }
    };
}

redraw_inputs!(A);
redraw_inputs!(A, B);
redraw_inputs!(A, B, C);
redraw_inputs!(A, B, C, D);
redraw_inputs!(A, B, C, D, E);
redraw_inputs!(A, B, C, D, E, F);
redraw_inputs!(A, B, C, D, E, F, G);
redraw_inputs!(A, B, C, D, E, F, G, H);

pub fn redraws_on<Inputs: RedrawInputs>() -> impl SystemCondition<()> {
    Inputs::changed_or_removed()
}

pub fn gui_clock(time: &Time<Real>) -> u64 {
    u64::try_from(time.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub fn layer_due<Kind: Component>(
    time: Res<Time<Real>>,
    layers: Query<&GuiLayer, With<Kind>>,
) -> bool {
    let now = gui_clock(&time);
    layers.iter().any(|layer| layer.due(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_layer::GuiBand;
    use bevy::ecs::system::RunSystemOnce;
    use core::time::Duration;

    #[derive(Component)]
    struct Marker;

    #[test]
    fn due_only_when_the_time_has_come() {
        let mut app = App::new();
        app.insert_resource(Time::<Real>::default());
        let layer = app
            .world_mut()
            .spawn((GuiLayer::new(GuiBand::Hud, 0), Marker))
            .id();
        let due = |app: &mut App| {
            app.world_mut()
                .run_system_once(layer_due::<Marker>)
                .unwrap()
        };

        assert!(!due(&mut app));
        app.world_mut()
            .get_mut::<GuiLayer>(layer)
            .unwrap()
            .redraw_at(100);
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(99));
        assert!(!due(&mut app));
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(1));
        assert!(due(&mut app));
    }
}

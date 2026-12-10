use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_local_world::WorldTypes;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_widget::{GuiInput, WidgetKind};
use mcrs_minecraft_font::{ClientLanguage, Font};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_menu::{Menu, widgets_of};
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, gui_clock};
use mcrs_minecraft_gui_screen::{BackdropInset, TopScreen, WorldShown};
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::create_world_screen::{self, CreateWorldScreen, NewWorldForm, create_world_menu};

fn tab_bar_bottom(menu: &Menu) -> Option<BackdropInset> {
    let bar = menu
        .widgets
        .iter()
        .find(|widget| widget.visible && matches!(widget.kind(), WidgetKind::TabBar(_)))?;
    let rect = bar.rect();
    Some(BackdropInset(rect.y.saturating_add(rect.height)))
}

fn create_menu(
    extent: GuiExtent,
    input: GuiInput,
    language: &ClientLanguage,
    font: &Font,
    types: &WorldTypes,
    form: &NewWorldForm,
) -> Option<Menu> {
    match types {
        WorldTypes::Ready(types) => create_world_menu(extent, input, language, font, types, form),
        WorldTypes::Loading | WorldTypes::Failed(_) => {
            Some(Menu::new(widgets_of(extent, input, [])?))
        }
    }
}

pub(crate) fn lay_out_create_world(
    mut screens: Query<
        (
            Entity,
            Option<&mut Menu>,
            Has<TopScreen>,
            Option<Ref<TopScreen>>,
            Option<&BackdropInset>,
        ),
        With<CreateWorldScreen>,
    >,
    (size, pointer, time): (Res<GuiSize>, Res<GuiPointer>, Res<Time<Real>>),
    (language, font): (Res<ClientLanguage>, Res<Font>),
    (options, world): (Res<ClientOptions>, Res<WorldShown>),
    (types, form): (Res<WorldTypes>, Res<NewWorldForm>),
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(size.width, size.height);
    for (screen, menu, is_top, top, inset) in &mut screens {
        if !is_top {
            continue;
        }
        let returned = top.is_some_and(|top| top.is_added())
            && menu.as_ref().is_none_or(|menu| !menu.is_added());
        let input = menu.as_ref().map_or_else(
            || GuiInput::new(pointer.point()),
            |menu| menu.widgets.input(),
        );
        let Some(mut built) = create_menu(extent, input, &language, &font, &types, &form) else {
            commands
                .entity(screen)
                .try_remove::<(Menu, BackdropInset)>();
            continue;
        };
        let next_inset = tab_bar_bottom(&built);
        match menu {
            Some(mut menu) if !returned && !types.is_changed() => {
                if menu.widgets.screen() != extent
                    || options.is_changed()
                    || language.is_changed()
                    || form.is_changed()
                    || world.is_changed()
                {
                    menu.rearrange(built);
                }
            }
            _ => {
                built.widgets.focus_initial(
                    Some(create_world_screen::NAME),
                    gui_clock(&time),
                    &mut events,
                );
                events.clear();
                commands.entity(screen).try_insert(built);
            }
        }
        if inset != next_inset.as_ref() {
            match next_inset {
                Some(next) => commands.entity(screen).try_insert(next),
                None => commands.entity(screen).try_remove::<BackdropInset>(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    mod jar {
        use mcrs_minecraft_gui_screen::{Backdrop, ScreenEntry, ScreenReplace};

        use super::super::*;
        use crate::create_world_screen::CreateWorldParent;
        use crate::menu_test_app::{advance, title_app, world_types};
        use crate::select_world_screen::SelectWorldScreen;

        fn backdrop_of<K: Component>(app: &mut App) -> (Backdrop, Option<BackdropInset>) {
            let world = app.world_mut();
            world
                .query_filtered::<(&Backdrop, Option<&BackdropInset>), With<K>>()
                .single(world)
                .map(|(backdrop, inset)| (*backdrop, inset.copied()))
                .unwrap()
        }

        #[test]
        fn the_background_starts_below_the_tab_bar_of_the_create_world_screen() {
            let mut app = title_app();
            app.insert_resource(WorldTypes::Ready(world_types()));
            let all = ScreenEntry {
                replace: ScreenReplace::All,
            };
            app.world_mut().spawn((
                CreateWorldScreen {
                    parent: CreateWorldParent::Title,
                },
                all,
            ));
            advance(&mut app, 0);
            let create = backdrop_of::<CreateWorldScreen>(&mut app);
            app.world_mut().spawn((SelectWorldScreen, all));
            advance(&mut app, 0);
            let select = backdrop_of::<SelectWorldScreen>(&mut app);
            assert_eq!(
                [create, select],
                [
                    (Backdrop::Default, Some(BackdropInset(24))),
                    (Backdrop::Default, None),
                ]
            );
        }
    }
}

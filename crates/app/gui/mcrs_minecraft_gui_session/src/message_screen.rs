use bevy::ecs::system::SystemParamItem;
use bevy::math::Vec2;
use bevy::prelude::*;
use mcrs_minecraft_client_local_world::WorldTypes;
use mcrs_minecraft_gui_geometry::{GuiExtent, GuiPoint, GuiRect};

use mcrs_minecraft_client_widget::Widget;
use mcrs_minecraft_font::{ClientLanguage, Font, Weight};
use mcrs_minecraft_gui_menu::WidgetScreen;
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_primitives::Shadow;
use mcrs_minecraft_gui_primitives::draw_outlined_box;
use mcrs_minecraft_gui_primitives::draw_str;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::EscapeRule;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::ScreenReplace;
use mcrs_minecraft_gui_screen::TopScreen;

const PADDING: i32 = 12;
const BOX_HEIGHT: i32 = 33;
const BELOW_CENTRE: i32 = 4;
const OUTLINE: u32 = 0xFFA0_A0A0;

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Screen, 2))]
pub struct MessageLayer;

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PreparesWorldCreation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMessage {
    ReadingWorldData,
    PreparingWorldCreation,
    SavingWorld,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(
    ScreenEntry = ScreenEntry { replace: ScreenReplace::All },
    EscapeRule = EscapeRule::Refuse,
    Backdrop = Backdrop::PanoramaOverWorld,
    MenuLayer
)]
pub struct MessageScreen(pub ScreenMessage);

pub fn spawn_message_screen(mut commands: Commands, message: ScreenMessage) {
    commands.spawn((MessageScreen(message), children![MessageLayer]));
}

impl WidgetScreen for MessageScreen {
    type Source = ();

    fn build_widgets(
        &self,
        _extent: GuiExtent,
        _language: &ClientLanguage,
        _font: &Font,
        _source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        Some(Vec::<Widget>::new())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MessageBox {
    pub(crate) rect: GuiRect,
    pub(crate) text: GuiPoint,
}

pub(crate) fn message_key(message: ScreenMessage) -> &'static str {
    match message {
        ScreenMessage::ReadingWorldData => "selectWorld.data_read",
        ScreenMessage::PreparingWorldCreation => "createWorld.preparing",
        ScreenMessage::SavingWorld => "menu.savingLevel",
    }
}

pub(crate) fn message_box(screen: GuiExtent, text_width: i32) -> MessageBox {
    let width = text_width.saturating_add(2 * PADDING);
    let x = screen.width / 2 - width / 2;
    let y = screen.height / 2 - BELOW_CENTRE;
    MessageBox {
        rect: GuiRect::new(x, y, width, BOX_HEIGHT),
        text: GuiPoint::new(x + PADDING, y + PADDING),
    }
}

pub(crate) fn draw(
    mut layers: Query<(&mut GuiLayer, &ChildOf), With<MessageLayer>>,
    messages: Query<(Option<&MessageScreen>, Has<PreparesWorldCreation>), With<TopScreen>>,
    types: Option<Res<WorldTypes>>,
    font: Option<Res<Font>>,
    language: Option<Res<ClientLanguage>>,
    size: Res<GuiSize>,
) {
    let preparing = types.is_some_and(|types| *types == WorldTypes::Loading);
    for (mut layer, parent) in &mut layers {
        let mut out = layer.redraw();
        let Ok((message, creating)) = messages.get(parent.parent()) else {
            continue;
        };
        let Some(message) = message
            .map(|screen| screen.0)
            .or_else(|| (creating && preparing).then_some(ScreenMessage::PreparingWorldCreation))
        else {
            continue;
        };
        let (Some(font), Some(language)) = (font.as_deref(), language.as_deref()) else {
            continue;
        };
        let text = language.get(message_key(message));
        let extent = GuiExtent::new(size.width, size.height);
        let placed = message_box(extent, font.str_width(text));
        draw_outlined_box(
            IRect::new(
                placed.rect.x,
                placed.rect.y,
                placed.rect.right(),
                placed.rect.bottom(),
            ),
            OUTLINE,
            &mut out,
        );
        let origin = Vec2::new(placed.text.x as f32, placed.text.y as f32);
        draw_str(
            font,
            origin,
            text,
            WHITE,
            Weight::Regular,
            Shadow::Drawn,
            &mut out,
        );
    }
}

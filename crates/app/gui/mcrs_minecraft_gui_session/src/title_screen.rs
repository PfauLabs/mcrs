use bevy::prelude::*;
use mcrs_minecraft_client_widget::{IconForm, TooltipDelay, Widget, WidgetKind};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_atlas::GuiSpriteId;
use mcrs_minecraft_gui_geometry::{BUTTON_HEIGHT, GuiExtent, GuiRect};
use mcrs_minecraft_gui_menu::{WidgetIcon, WidgetTooltip};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::Backdrop;
use mcrs_minecraft_gui_screen::EscapeRule;
use mcrs_minecraft_gui_screen::ScreenEntry;
use mcrs_minecraft_gui_screen::WorldPause;
use mcrs_minecraft_widget_kernel::WidgetId;

pub const SINGLEPLAYER: WidgetId = WidgetId(0);
pub const ACCESSIBILITY: WidgetId = WidgetId(1);
pub const OPTIONS: WidgetId = WidgetId(2);
pub const QUIT: WidgetId = WidgetId(3);

const ROW: i32 = 24;
const FULL_WIDTH: i32 = 200;
const HALF_WIDTH: i32 = 98;
const ICON_BUTTON: i32 = 20;
const ICON: i32 = 15;
const SMALLEST_WIDTH: i32 = 320;
const EDGE: i32 = 2;
const VERSION_GAP: i32 = 4;
const TEXT_LINE: i32 = 10;
const NOTICE_LINE: i32 = 9;

const NOTICE: [&[&str]; 2] = [
    &["mcrs", "is", "licensed", "under", "MIT OR Apache-2.0."],
    &[
        "Not",
        "an",
        "official",
        "Minecraft",
        "product.",
        "Not",
        "approved",
        "by",
        "or",
        "associated",
        "with",
        "Mojang",
        "or",
        "Microsoft.",
    ],
];

#[derive(Resource, Clone, Copy)]
pub struct SingleplayerEntry(pub fn(Commands));

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(
    ScreenEntry,
    MenuLayer,
    Backdrop = Backdrop::Panorama,
    WorldPause = WorldPause::Pause,
    EscapeRule = EscapeRule::Refuse
)]
pub struct TitleScreen {
    state: TitleScreenState,
    focus: Option<WidgetId>,
}

impl TitleScreen {
    pub(crate) const FIRST: Self = Self {
        state: TitleScreenState::Waiting,
        focus: None,
    };

    pub(crate) const AGAIN: Self = Self {
        state: TitleScreenState::Shown,
        focus: None,
    };

    #[must_use]
    pub const fn focused(focus: WidgetId) -> Self {
        Self {
            focus: Some(focus),
            ..Self::AGAIN
        }
    }

    #[must_use]
    pub(crate) const fn initial_focus(&self) -> Option<WidgetId> {
        self.focus
    }

    pub(crate) fn state_mut(&mut self) -> &mut TitleScreenState {
        &mut self.state
    }
}

pub(crate) fn title_screen(screen: GuiExtent, language: &ClientLanguage) -> [Widget; 4] {
    let top = screen.height / 4 + 48;
    let centre = screen.width / 2;
    let button =
        |id, rect, key| Widget::new(id, rect, language.get(key).to_owned(), WidgetKind::Button);
    let single = button(
        SINGLEPLAYER,
        GuiRect::new(centre - 100, top, FULL_WIDTH, BUTTON_HEIGHT),
        "menu.singleplayer",
    );
    let mut accessibility = Widget::new(
        ACCESSIBILITY,
        GuiRect::new(
            centre - ICON_BUTTON / 2,
            top + ROW,
            ICON_BUTTON,
            ICON_BUTTON,
        ),
        language.get("options.accessibility").to_owned(),
        WidgetKind::IconButton {
            icon: GuiExtent::new(ICON, ICON),
            form: IconForm::IconOnly,
        },
    );
    accessibility.tooltip = Some(TooltipDelay::default());
    [
        single,
        accessibility,
        button(
            OPTIONS,
            GuiRect::new(centre - 100, top + 2 * ROW, HALF_WIDTH, BUTTON_HEIGHT),
            "menu.options",
        ),
        button(
            QUIT,
            GuiRect::new(centre + 2, top + 2 * ROW, HALF_WIDTH, BUTTON_HEIGHT),
            "menu.quit",
        ),
    ]
}

pub(crate) const ACCESSIBILITY_ICON: WidgetIcon = WidgetIcon {
    widget: ACCESSIBILITY,
    sprite: GuiSpriteId::IconAccessibility,
};

pub(crate) fn accessibility_tooltip(language: &ClientLanguage) -> WidgetTooltip {
    WidgetTooltip {
        widget: ACCESSIBILITY,
        text: vec![Span::new(
            language.get("options.accessibility.tooltip"),
            WHITE,
        )],
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TitleText {
    pub(crate) text: String,
    pub(crate) at: GuiRect,
}

pub(crate) fn version_text(screen: GuiExtent, font: &Font) -> TitleText {
    let text = format!("Minecraft {}", VERSION.name);
    let width = font.str_width(&text);
    let at = GuiRect::new(EDGE, screen.height - TEXT_LINE, width, NOTICE_LINE);
    TitleText { text, at }
}

pub(crate) fn notice_lines(screen: GuiExtent, font: &Font) -> Vec<TitleText> {
    let version = version_text(screen, font).at.width;
    let limit = SMALLEST_WIDTH - EDGE - VERSION_GAP - (EDGE + version);
    let mut lines: Vec<String> = Vec::new();
    for part in NOTICE {
        let mut line = String::new();
        for piece in part {
            let longer = if line.is_empty() {
                (*piece).to_owned()
            } else {
                format!("{line} {piece}")
            };
            if line.is_empty() || font.str_width(&longer) <= limit {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, (*piece).to_owned()));
            }
        }
        lines.push(line);
    }
    let count = lines.len() as i32;
    lines
        .into_iter()
        .zip(0..)
        .map(|(line, index)| {
            let width = font.str_width(&line);
            let top = screen.height - TEXT_LINE - NOTICE_LINE * (count - 1 - index);
            let at = GuiRect::new(screen.width - EDGE - width, top, width, NOTICE_LINE);
            TitleText { text: line, at }
        })
        .collect()
}

const FADE_DELAY_MS: u64 = 1000;
const FADE_MS: u32 = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TitleScreenState {
    #[default]
    Waiting,
    FadingSince(u64),
    Shown,
}

impl TitleScreenState {
    #[must_use]
    pub(crate) fn at(self, now_ms: u64) -> Self {
        match self {
            Self::Waiting => Self::FadingSince(now_ms),
            Self::FadingSince(start)
                if now_ms.saturating_sub(start) > FADE_DELAY_MS + u64::from(FADE_MS) =>
            {
                Self::Shown
            }
            Self::FadingSince(_) | Self::Shown => self,
        }
    }

    #[must_use]
    pub(crate) fn alpha(self, now_ms: u64) -> u32 {
        let Self::FadingSince(start) = self else {
            return 255;
        };
        let elapsed = now_ms.saturating_sub(start);
        let fading = u32::try_from(elapsed.saturating_sub(FADE_DELAY_MS))
            .ok()
            .filter(|&shown| shown < FADE_MS);
        let Some(shown) = fading else {
            return 255;
        };
        let scaled = shown * 255;
        scaled / FADE_MS + u32::from(!scaled.is_multiple_of(FADE_MS))
    }
}

#[cfg(test)]
mod tests {
    mod jar {
        use mcrs_minecraft_gui_geometry::GuiPoint;

        use super::super::*;
        use mcrs_minecraft_gui_primitives::gui_test_assets::GUI;
        use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_font;
        use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_language;

        #[test]
        fn the_title_widgets_and_the_notice_lines_sit_where_the_title_screen_places_them() {
            let language = corpus_language();
            let font = corpus_font();
            let version = format!("Minecraft {}", mcrs_minecraft_core::VERSION.name);
            let cases = [
                (
                    GUI,
                    [
                        ("Singleplayer", GuiRect::new(113, 108, 200, 20)),
                        ("Accessibility Settings...", GuiRect::new(203, 132, 20, 20)),
                        ("Options...", GuiRect::new(113, 156, 98, 20)),
                        ("Quit Game", GuiRect::new(215, 156, 98, 20)),
                        (
                            "mcrs is licensed under MIT OR Apache-2.0.",
                            GuiRect::new(212, 212, 213, 9),
                        ),
                        (
                            "Not an official Minecraft product. Not approved",
                            GuiRect::new(185, 221, 240, 9),
                        ),
                        (
                            "by or associated with Mojang or Microsoft.",
                            GuiRect::new(208, 230, 217, 9),
                        ),
                        (&version, GuiRect::new(2, 230, 71, 9)),
                    ],
                ),
                (
                    GuiExtent::new(320, 240),
                    [
                        ("Singleplayer", GuiRect::new(60, 108, 200, 20)),
                        ("Accessibility Settings...", GuiRect::new(150, 132, 20, 20)),
                        ("Options...", GuiRect::new(60, 156, 98, 20)),
                        ("Quit Game", GuiRect::new(162, 156, 98, 20)),
                        (
                            "mcrs is licensed under MIT OR Apache-2.0.",
                            GuiRect::new(105, 212, 213, 9),
                        ),
                        (
                            "Not an official Minecraft product. Not approved",
                            GuiRect::new(78, 221, 240, 9),
                        ),
                        (
                            "by or associated with Mojang or Microsoft.",
                            GuiRect::new(101, 230, 217, 9),
                        ),
                        (&version, GuiRect::new(2, 230, 71, 9)),
                    ],
                ),
            ];
            for (extent, expected) in cases {
                let widgets = title_screen(extent, language);
                let placed: Vec<(String, GuiRect)> = widgets
                    .iter()
                    .map(|widget| (widget.caption.clone(), widget.rect()))
                    .chain(
                        notice_lines(extent, font)
                            .into_iter()
                            .chain([version_text(extent, font)])
                            .map(|line| (line.text, line.at)),
                    )
                    .collect();
                let expected = expected.map(|(text, rect)| (text.to_owned(), rect));
                assert_eq!(placed, expected, "at {extent:?}");
            }
            let [_, accessibility, ..] = title_screen(GUI, language);
            assert_eq!(accessibility.icon_origin(0), Some(GuiPoint::new(206, 135)));
        }
    }
}

use bevy::math::IVec2;
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_jar::LocalAssetIndex;
use mcrs_minecraft_client_options::{ClientOptions, LanguageCode};
use mcrs_minecraft_client_widget::{GuiInput, Widget, WidgetKind};
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_geometry::{
    BUTTON_HEIGHT, DONE_BUTTON_WIDTH, FOOTER_HEIGHT, GuiExtent, GuiRect, HEADER_HEIGHT,
};
use mcrs_minecraft_gui_menu::{Menu, MenuEvent, MenuEventKind, RowContent, RowLine, widgets_of};
use mcrs_minecraft_gui_menu_draw::MenuLayer;
use mcrs_minecraft_gui_scene::{GuiPointer, GuiSize, WHITE, gui_clock};
use mcrs_minecraft_gui_screen::{ScreenEntry, ScreenStack, WorldPause};
use mcrs_minecraft_widget_kernel::{SelectionList, WidgetEvent};
use serde::Deserialize;

use crate::option_sub_screen::{self, option_sub_screen};

const ROW_HEIGHT: i32 = 18;
const ROW_WIDTH: i32 = 220;
const ROW_INSET_DOUBLE: i32 = 4;
const ROW_TEXT_TOP: i32 = 3;
const METADATA_SCAN_LIMIT: usize = 32;

const KNOWN_LABELS: [(&str, &str); 12] = [
    ("en_us", "English (United States)"),
    ("ru_ru", "Русский (Россия)"),
    ("uk_ua", "Українська (Україна)"),
    ("de_de", "Deutsch (Deutschland)"),
    ("fr_fr", "Français (France)"),
    ("es_es", "Español (España)"),
    ("it_it", "Italiano (Italia)"),
    ("pt_br", "Português (Brasil)"),
    ("pl_pl", "Polski (Polska)"),
    ("ja_jp", "日本語 (日本)"),
    ("zh_cn", "简体中文 (中国大陆)"),
    ("ko_kr", "한국어 (대한민국)"),
];

#[derive(Deserialize)]
struct LanguageMeta {
    #[serde(rename = "language.name")]
    name: Option<String>,
    #[serde(rename = "language.region")]
    region: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageEntry {
    pub code: LanguageCode,
    pub label: String,
}

#[derive(Resource, Debug)]
pub struct LanguageCatalog {
    index: Option<LocalAssetIndex>,
    entries: Vec<LanguageEntry>,
    discovered: bool,
}

impl Default for LanguageCatalog {
    fn default() -> Self {
        Self {
            index: None,
            entries: vec![english_entry()],
            discovered: false,
        }
    }
}

impl LanguageCatalog {
    #[must_use]
    pub fn discover() -> Self {
        Self::from_index(LocalAssetIndex::discover())
    }

    #[must_use]
    pub fn from_index(index: Option<LocalAssetIndex>) -> Self {
        let mut entries = vec![english_entry()];
        if let Some(ref asset_index) = index {
            let codes = asset_index.language_codes();
            let read_meta = codes.len() <= METADATA_SCAN_LIMIT;
            for raw_code in codes {
                let Some(code) = LanguageCode::parse(&raw_code) else {
                    continue;
                };
                if code == LanguageCode::EN_US {
                    continue;
                }
                let label = resolve_label(asset_index, code, read_meta);
                entries.push(LanguageEntry { code, label });
            }
        }
        Self {
            index,
            entries,
            discovered: true,
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[LanguageEntry] {
        &self.entries
    }

    #[must_use]
    pub fn index(&self) -> Option<&LocalAssetIndex> {
        self.index.as_ref()
    }

    pub(crate) fn is_discovered(&self) -> bool {
        self.discovered
    }
}

fn english_entry() -> LanguageEntry {
    LanguageEntry {
        code: LanguageCode::EN_US,
        label: "English (United States)".to_owned(),
    }
}

fn resolve_label(index: &LocalAssetIndex, code: LanguageCode, read_meta: bool) -> String {
    if read_meta
        && let Some(bytes) = index.read_object(&format!("minecraft/lang/{code}.json"))
        && let Ok(meta) = serde_json::from_slice::<LanguageMeta>(&bytes)
        && let Some(label) = format_meta_label(meta)
    {
        return label;
    }
    KNOWN_LABELS
        .iter()
        .find_map(|(known, label)| (*known == code.as_str()).then(|| (*label).to_owned()))
        .unwrap_or_else(|| code.as_str().to_owned())
}

fn format_meta_label(meta: LanguageMeta) -> Option<String> {
    let name = meta.name.filter(|text| !text.is_empty())?;
    match meta.region.filter(|text| !text.is_empty()) {
        Some(region) => Some(format!("{name} ({region})")),
        None => Some(name),
    }
}

pub fn apply_language(
    code: LanguageCode,
    index: Option<&LocalAssetIndex>,
    language: &mut ClientLanguage,
) -> bool {
    if code == LanguageCode::EN_US {
        language.reset_to_base();
        return true;
    }
    let applied = index
        .and_then(|index| index.read_object(&format!("minecraft/lang/{code}.json")))
        .is_some_and(|bytes| language.apply_overlay_json(code.as_str(), &bytes).is_ok());
    if !applied {
        language.reset_to_base();
    }
    applied
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[require(ScreenEntry, MenuLayer, WorldPause = WorldPause::Pause)]
pub struct LanguageScreen;

pub(crate) fn language_screen(
    screen: GuiExtent,
    language: &ClientLanguage,
    font: &Font,
    entries: &[LanguageEntry],
    current: LanguageCode,
) -> Option<([Widget; 3], Vec<RowContent>)> {
    let [title, done] = option_sub_screen(
        screen,
        language,
        font,
        "options.language.title",
        GuiExtent::new(DONE_BUTTON_WIDTH, BUTTON_HEIGHT),
    )?;
    let height = screen
        .height
        .saturating_sub(HEADER_HEIGHT.saturating_add(FOOTER_HEIGHT))
        .max(0);
    let area = GuiRect::new(0, HEADER_HEIGHT, screen.width, height);
    let mut list = SelectionList::new(entries.len(), ROW_HEIGHT).with_row_width(ROW_WIDTH);
    let selected = entries.iter().position(|entry| entry.code == current);
    list.select(area, selected, false);
    let rows = language_rows(entries, font);
    let list_widget = Widget::new(
        option_sub_screen::LIST,
        area,
        String::new(),
        WidgetKind::SelectionList(list),
    );
    Some(([title, list_widget, done], rows))
}

fn language_rows(entries: &[LanguageEntry], font: &Font) -> Vec<RowContent> {
    let inner_width = ROW_WIDTH.saturating_sub(ROW_INSET_DOUBLE);
    entries
        .iter()
        .enumerate()
        .map(|(row, entry)| {
            let x = inner_width
                .saturating_sub(font.str_width(&entry.label))
                .max(0)
                / 2;
            RowContent {
                list: option_sub_screen::LIST,
                row,
                icon: None,
                lines: vec![RowLine {
                    offset: IVec2::new(x, ROW_TEXT_TOP),
                    spans: vec![Span::new(entry.label.clone(), WHITE)],
                }],
            }
        })
        .collect()
}

fn language_menu(
    extent: GuiExtent,
    input: GuiInput,
    language: &ClientLanguage,
    font: &Font,
    entries: &[LanguageEntry],
    current: LanguageCode,
) -> Option<Menu> {
    let (widgets, rows) = language_screen(extent, language, font, entries, current)?;
    let mut menu = Menu::new(widgets_of(extent, input, widgets)?);
    menu.rows = rows;
    Some(menu)
}

pub(crate) fn catalog_undiscovered(catalog: Res<LanguageCatalog>) -> bool {
    !catalog.is_discovered()
}

pub(crate) fn discover_language_catalog(mut catalog: ResMut<LanguageCatalog>) {
    if !catalog.is_discovered() {
        *catalog = LanguageCatalog::discover();
    }
}

fn opener_input(stack: &ScreenStack, menus: &Query<&mut Menu>, screen: Entity) -> Option<GuiInput> {
    let below = stack.index_of(screen)?.checked_sub(1)?;
    let opener = stack.iter().nth(below)?;
    menus.get(opener).ok().map(|menu| menu.widgets.input())
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LanguageLayoutSource<'w> {
    size: Res<'w, GuiSize>,
    pointer: Res<'w, GuiPointer>,
    options: Res<'w, ClientOptions>,
    language: Res<'w, ClientLanguage>,
    font: Res<'w, Font>,
    catalog: Res<'w, LanguageCatalog>,
    time: Res<'w, Time<Real>>,
}

pub(crate) fn lay_out_language_screen(
    screens: Query<Entity, With<LanguageScreen>>,
    mut menus: Query<&mut Menu>,
    stack: Res<ScreenStack>,
    source: LanguageLayoutSource,
    mut commands: Commands,
    mut events: Local<Vec<WidgetEvent>>,
) {
    let extent = GuiExtent::new(source.size.width, source.size.height);
    for screen in &screens {
        if let Ok(mut menu) = menus.get_mut(screen) {
            let needs_update = menu.widgets.screen() != extent
                || source.size.is_changed()
                || source.options.is_changed()
                || source.language.is_changed()
                || source.catalog.is_changed();
            if !needs_update {
                continue;
            }
            if let Some(built) = language_menu(
                extent,
                menu.widgets.input(),
                &source.language,
                &source.font,
                source.catalog.entries(),
                source.options.language,
            ) {
                let row_count = source.catalog.entries().len();
                let current_rows = match menu.widgets.get(option_sub_screen::LIST).map(Widget::kind)
                {
                    Some(WidgetKind::SelectionList(list)) => list.rows(),
                    _ => 0,
                };
                if current_rows != row_count {
                    menu.widgets.set_rows(option_sub_screen::LIST, row_count);
                }
                let rows = built.rows.clone();
                menu.rearrange(built);
                menu.rows = rows;
            }
            continue;
        }
        let input = opener_input(&stack, &menus, screen)
            .unwrap_or_else(|| GuiInput::new(source.pointer.point()));
        let Some(mut built) = language_menu(
            extent,
            input,
            &source.language,
            &source.font,
            source.catalog.entries(),
            source.options.language,
        ) else {
            continue;
        };
        built
            .widgets
            .focus_initial(None, gui_clock(&source.time), &mut events);
        events.clear();
        commands.entity(screen).try_insert(built);
    }
}

pub(crate) fn follow_language_screen(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<LanguageScreen>>,
    catalog: Res<LanguageCatalog>,
    mut options: ResMut<ClientOptions>,
    mut language: ResMut<ClientLanguage>,
    mut commands: Commands,
) {
    for event in events.read() {
        if screens.get(event.screen).is_err() {
            continue;
        }
        match event.kind {
            MenuEventKind::Widget(WidgetEvent::SelectionChanged {
                widget: option_sub_screen::LIST,
                row: Some(row),
            }) => {
                select_language_row(row, &catalog, options.reborrow(), language.reborrow());
            }
            MenuEventKind::Widget(WidgetEvent::RowActivated {
                widget: option_sub_screen::LIST,
                row,
            }) => {
                select_language_row(row, &catalog, options.reborrow(), language.reborrow());
                commands.entity(event.screen).try_despawn();
            }
            MenuEventKind::Widget(WidgetEvent::Activated {
                widget: option_sub_screen::DONE,
                ..
            }) => {
                commands.entity(event.screen).try_despawn();
            }
            _ => {}
        }
    }
}

fn select_language_row(
    row: usize,
    catalog: &LanguageCatalog,
    options: Mut<'_, ClientOptions>,
    mut language: Mut<'_, ClientLanguage>,
) {
    let Some(entry) = catalog.entries().get(row) else {
        return;
    };
    options
        .map_unchanged(|options| &mut options.language)
        .set_if_neq(entry.code);
    apply_language(entry.code, catalog.index(), &mut language);
}

#[cfg(test)]
pub(crate) fn selected_row_index(menu: &Menu) -> Option<usize> {
    match menu.widgets.get(option_sub_screen::LIST).map(Widget::kind) {
        Some(WidgetKind::SelectionList(list)) => list.selected(),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) const LIST: mcrs_minecraft_widget_kernel::WidgetId = option_sub_screen::LIST;

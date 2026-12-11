use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_engine_inventory_menu::{MenuParts, Menus};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_slots::{SlotRef, Slots};
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_gui_geometry::{GuiExtent, GuiPoint, GuiRect, TOOLTIP_WRAP_WIDTH};
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_tooltip::{
    AttackBases, TooltipDetail, TooltipInputs, TooltipView, append_tooltip_parts,
};
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_widget_kernel::{TooltipAnchor, TooltipRequest, WidgetId};

use crate::container_draw::ContainerLayer;
use crate::menu_screen_kind::MenuScreens;
use mcrs_minecraft_font::{ClientLanguage, Font, Span, Wrap, text_spans, wrap};
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_primitives::{LineGap, Tooltip};
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_scene::gui_clock;

const GRID_WIDGETS: u32 = 1 << 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipSlot {
    Entry(u16),
    Grid(u16),
}

impl TooltipSlot {
    fn widget(self) -> WidgetId {
        match self {
            Self::Entry(entry) => WidgetId(u32::from(entry)),
            Self::Grid(slot) => WidgetId(GRID_WIDGETS + u32::from(slot)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum HoveredStack<'a> {
    Entity(Entity),
    Value(&'a ItemStack),
}

#[derive(Clone, Copy, Debug)]
pub struct HoveredItem<'a> {
    pub menu: Entity,
    pub slot: TooltipSlot,
    pub stack: HoveredStack<'a>,
    pub bounds: GuiRect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooltipStyle {
    pub view: TooltipView,
    pub detail: TooltipDetail,
    pub attack: AttackBases,
}

#[derive(Clone, Debug)]
struct ShownStack {
    menu: Entity,
    slot: TooltipSlot,
    stack: Option<Entity>,
    value: ItemStack,
    style: TooltipStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HoverStart {
    menu: Entity,
    slot: TooltipSlot,
    millis: u64,
}

#[derive(Default)]
pub struct MenuItemTooltip {
    shown: Option<ShownStack>,
    start: Option<HoverStart>,
    parts: Vec<Text>,
    added: Vec<Text>,
    spans: Vec<Span>,
    lines: Vec<Vec<Span>>,
}

pub struct LineSources<'a> {
    pub items: &'a ItemTable,
    pub registries: &'a CurrentRegistries,
    pub language: &'a ClientLanguage,
    pub font: &'a Font,
}

impl MenuItemTooltip {
    pub fn forget(&mut self) {
        self.shown = None;
    }

    pub fn leave(&mut self) {
        self.start = None;
    }

    pub fn follow(
        &mut self,
        hovered: HoveredItem,
        style: TooltipStyle,
        stacks: &mut Stacks,
        sources: &LineSources,
        added: impl FnOnce(&ItemStack, &mut Vec<Text>),
    ) {
        let current = self.shown.as_ref().is_some_and(|shown| {
            shown.menu == hovered.menu
                && shown.slot == hovered.slot
                && shown.style == style
                && match hovered.stack {
                    HoveredStack::Entity(stack) => {
                        shown.stack == Some(stack) && stacks.equals_value(stack, &shown.value)
                    }
                    HoveredStack::Value(value) => shown.stack.is_none() && shown.value.exact(value),
                }
        });
        if current {
            return;
        }
        self.lines.clear();
        let (stack, value) = match hovered.stack {
            HoveredStack::Entity(stack) => (Some(stack), stacks.to_value(stack)),
            HoveredStack::Value(value) => (None, Some(value.clone())),
        };
        let shown = value.map(|value| ShownStack {
            menu: hovered.menu,
            slot: hovered.slot,
            stack,
            value,
            style,
        });
        if let Some(shown) = &shown {
            self.write(&shown.value, style, sources, added);
        }
        self.shown = shown;
    }

    fn write(
        &mut self,
        stack: &ItemStack,
        style: TooltipStyle,
        sources: &LineSources,
        added: impl FnOnce(&ItemStack, &mut Vec<Text>),
    ) {
        let items = sources.items;
        let mut inputs = TooltipInputs::new(style.attack);
        inputs.view = style.view;
        inputs.detail = style.detail;
        self.parts.clear();
        let names = RegistryNames::new(sources.registries, items);
        append_tooltip_parts(stack, items, &names, &inputs, &mut self.parts);
        if !self.parts.is_empty() {
            self.added.clear();
            added(stack, &mut self.added);
            let after_first = 1..1;
            self.parts.splice(after_first, self.added.drain(..));
        }
        self.spans.clear();
        for (index, part) in self.parts.iter().enumerate() {
            if index > 0 {
                self.spans.push(Span::new("\n", WHITE));
            }
            match part.map(&ItemHoverMap) {
                Ok(part) => self
                    .spans
                    .extend(text_spans(&part, sources.language, WHITE)),
                Err(_) => self
                    .spans
                    .push(Span::new(sources.language.plain_text(part), WHITE)),
            }
        }
        wrap(
            &self.spans,
            TOOLTIP_WRAP_WIDTH,
            Wrap::Tooltip,
            sources.font,
            &mut self.lines,
        );
    }

    pub fn request(
        &mut self,
        hovered: HoveredItem,
        now_ms: u64,
        pointer: GuiPoint,
        size: GuiSize,
        request: &mut Tooltip,
    ) -> Option<u64> {
        if self.lines.is_empty() {
            self.start = None;
            return None;
        }
        let start = match self.start {
            Some(start) if start.menu == hovered.menu && start.slot == hovered.slot => start,
            _ => *self.start.insert(HoverStart {
                menu: hovered.menu,
                slot: hovered.slot,
                millis: now_ms,
            }),
        };
        if now_ms <= start.millis {
            return start.millis.checked_add(1);
        }
        let screen = GuiExtent::new(size.width, size.height);
        request.request_widget_lines(
            TooltipRequest {
                widget: hovered.slot.widget(),
                bounds: hovered.bounds,
                screen,
                anchor: TooltipAnchor::Mouse(pointer),
            },
            None,
            LineGap::AfterFirst,
            &self.lines,
        );
        None
    }
}

pub fn tooltip_detail(config: &GuiConfig) -> TooltipDetail {
    if config.advanced_tooltips {
        TooltipDetail::Advanced
    } else {
        TooltipDetail::Basic
    }
}

fn hovered_entry<'a>(
    size: GuiSize,
    pointer: GuiPoint,
    menu: Entity,
    layout: &MenuLayout,
    parts: &MenuParts,
    occupant: impl Fn(SlotRef) -> Option<Entity>,
) -> Option<HoveredItem<'a>> {
    let geometry = MenuGeometry::of_layout(layout)?;
    let corner = geometry.window(size.width, size.height);
    let Clicked::Entry(entry) = geometry.clicked_at(corner, pointer) else {
        return None;
    };
    let area = geometry.entry_area(entry)?;
    let stack = layout
        .entry(entry)
        .and_then(|slot| parts.slot(slot))
        .and_then(occupant)?;
    Some(HoveredItem {
        menu,
        slot: TooltipSlot::Entry(entry),
        stack: HoveredStack::Entity(stack),
        bounds: GuiRect::new(
            corner.x.saturating_add(area.x),
            corner.y.saturating_add(area.y),
            area.width,
            area.height,
        ),
    })
}

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(12))]
pub(crate) fn request_menu_item_tooltip(
    player: Query<(&PlayerHolders, &Menus, Option<&AttributeInstances>)>,
    menus: Query<(&MenuLayout, &MenuParts)>,
    holders: Query<&Slots>,
    mut stacks: Stacks,
    items: Res<ItemTable>,
    registries: Option<Res<CurrentRegistries>>,
    language: Option<Res<ClientLanguage>>,
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    config: Res<GuiConfig>,
    screens: MenuScreens,
    time: Res<Time<Real>>,
    size: Res<GuiSize>,
    pointer: Res<GuiPointer>,
    mut container: Single<(&mut Tooltip, &mut GuiLayer), With<ContainerLayer>>,
    mut tooltip: Local<MenuItemTooltip>,
) {
    let shown = (player.single().ok()).and_then(|(_, menus, _)| screens.on_top(menus));
    let (Some(language), Some(atlas), Some(font), Some(registries), Some(_)) =
        (language, atlas, font, registries, shown)
    else {
        tooltip.leave();
        return;
    };
    if language.is_changed()
        || items.is_changed()
        || registries.is_changed()
        || atlas.is_changed()
        || font.is_changed()
    {
        tooltip.forget();
    }
    let occupant = |slot: SlotRef| holders.get(slot.holder).ok()?.get(usize::from(slot.index));
    let pointer = pointer.point();
    let player = player.single().ok();
    let attack = AttackBases::of(
        player.and_then(|(_, _, instances)| instances),
        attribute_bases(EntityType::Player),
    );
    let hovered = player.and_then(|(player, player_menus, _)| {
        let cursor = SlotRef {
            holder: player.cursor,
            index: 0,
        };
        if occupant(cursor).is_some() {
            return None;
        }
        let menu = player_menus.open()?;
        let (layout, parts) = menus.get(menu).ok()?;
        hovered_entry(*size, pointer, menu, layout, parts, occupant)
    });
    let Some(hovered) = hovered else {
        tooltip.leave();
        return;
    };
    let style = TooltipStyle {
        view: TooltipView::Standard,
        detail: tooltip_detail(&config),
        attack,
    };
    let sources = LineSources {
        items: &items,
        registries: &registries,
        language: &language,
        font: &font,
    };
    tooltip.follow(hovered, style, &mut stacks, &sources, |_, _| {});
    let now_ms = gui_clock(&time);
    let (request, layer) = &mut *container;
    if let Some(at) = tooltip.request(hovered, now_ms, pointer, *size, request) {
        layer.redraw_at(at);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
    use mcrs_minecraft_engine_inventory_menu::{MenuButtons, MenuCommandsExt};
    use mcrs_minecraft_engine_item::{ItemCommandsExt, ItemPlugin, StackCommandsExt};
    use mcrs_minecraft_entity_attribute::InstanceEdit;
    use mcrs_minecraft_inventory_file::PlayerItems;
    use mcrs_minecraft_item_shape::NameLookup;
    use mcrs_minecraft_item_shape::NameTable;
    use mcrs_minecraft_item_stack::{Count, Kind};
    use mcrs_minecraft_item_stack_wire::read_wire;
    use mcrs_minecraft_menu_key::menu_keys::MenuType;
    use mcrs_minecraft_player_holders::{PlayerHoldersPlugin, restore_holders};
    use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
    use mcrs_minecraft_resource::ResourceLocation;
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_test_alloc::CountingAllocator;

    use super::*;
    use crate::container_test_app::insert_gui_assets;
    use crate::menu_screen_kind::ContainerScreen;
    use mcrs_minecraft_gui_primitives::gui_test_assets::GUI;
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;

    fn stack(items: &ItemTable, item: &str) -> ItemStack {
        let name = ResourceLocation::read(item).unwrap();
        let kind = Kind(items.id(NameTable::Item, name).unwrap());
        ItemStack::new(kind, Count::new(1).unwrap())
    }

    fn renamed_stone(items: &ItemTable) -> ItemStack {
        const CUSTOM_NAME: u8 = 6;
        let kind = stack(items, "minecraft:stone").kind();
        let kind = u8::try_from(kind.0).unwrap();
        let wire = [
            1,
            kind,
            1,
            0,
            CUSTOM_NAME,
            0x08,
            0,
            4,
            b'R',
            b'o',
            b'c',
            b'k',
        ];
        let names = RegistryNames::new(test_registries(), items);
        let template = read_wire(&mut wire.as_slice(), &names).unwrap().unwrap();
        ItemStack::normalize(template, items)
    }

    fn chest_app() -> (App, Entity) {
        let items = test_item_table();
        let renamed = renamed_stone(&items);
        let plain = stack(&items, "minecraft:stone");
        let mut app = App::new();
        insert_gui_assets(app.world_mut());
        app.insert_resource(items)
            .insert_resource(CurrentRegistries::new(test_registries().clone()))
            .insert_resource(ClientLanguage::load(ResourceSet::corpus().files()).unwrap())
            .insert_resource(GuiConfig {
                scale: 1,
                cursor: None,
                frozen_ticks: None,
                advanced_tooltips: false,
            })
            .insert_resource(GuiSize {
                width: GUI.width,
                height: GUI.height,
                scale: 1,
                framebuffer: UVec2::new(GUI.width.unsigned_abs(), GUI.height.unsigned_abs()),
            })
            .insert_resource(GuiPointer::default())
            .init_resource::<Time<Real>>()
            .add_plugins((GuiScreenPlugin, ItemPlugin::default(), PlayerHoldersPlugin))
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(
                Update,
                (
                    |mut tooltips: Query<&mut Tooltip>| {
                        for mut tooltip in &mut tooltips {
                            tooltip.clear();
                        }
                    },
                    request_menu_item_tooltip,
                )
                    .chain()
                    .run_if(resource_exists::<ItemTable>),
            );
        let world = app.world_mut();
        world.spawn(ContainerLayer);
        let player = world.spawn_empty().id();
        world
            .run_system_cached_with(restore_holders, (player, PlayerItems::default()))
            .unwrap();
        world.flush();
        let chest = world.spawn(Slots::new(27)).id();
        let mut commands = world.commands();
        commands.entity(player).open_menu(
            MenuLayout::of(MenuType::Generic9x3).unwrap(),
            MenuParts::new([chest, player]).unwrap(),
            MenuButtons::default(),
        );
        commands.spawn_stack(renamed).put_at(chest, 0);
        commands.spawn_stack(plain).put_at(chest, 1);
        world.flush();
        let menu = open_menu(&mut app, player);
        app.world_mut().entity_mut(menu).insert(ContainerScreen);
        (app, player)
    }

    fn open_menu(app: &mut App, player: Entity) -> Entity {
        app.world().get::<Menus>(player).unwrap().open().unwrap()
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    fn frame(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::from_millis(5));
        app.update();
    }

    fn shown_lines(app: &App) -> Vec<String> {
        let request = app
            .world()
            .try_query::<&Tooltip>()
            .unwrap()
            .single(app.world())
            .unwrap();
        let lines = request.lines().unwrap_or_default();
        lines
            .iter()
            .map(|line| line.iter().map(|span| span.text.as_str()).collect())
            .collect()
    }

    fn hover(app: &mut App, entry: u16) -> Option<String> {
        let layout = MenuLayout::of(MenuType::Generic9x3).unwrap();
        let geometry = MenuGeometry::of_layout(&layout).unwrap();
        let corner = geometry.window(GUI.width, GUI.height);
        let at = geometry.entry(entry).unwrap();
        app.world_mut()
            .resource_mut::<GuiPointer>()
            .set_if_neq(GuiPointer::new(
                IVec2::new(corner.x + at.x + 8, corner.y + at.y + 8).as_dvec2(),
            ));
        frame(app);
        frame(app);
        shown_lines(app).into_iter().next()
    }

    #[test]
    fn the_hovered_entry_shows_the_name_of_its_stack_unless_the_cursor_holds_one() {
        let (mut app, player) = chest_app();
        assert_eq!(hover(&mut app, 0).as_deref(), Some("Rock"));
        assert_eq!(hover(&mut app, 1).as_deref(), Some("Stone"));
        assert_eq!(hover(&mut app, 2), None);
        let cursor = app.world().get::<PlayerHolders>(player).unwrap().cursor;
        let carried = stack(app.world().resource::<ItemTable>(), "minecraft:dirt");
        let world = app.world_mut();
        world.commands().spawn_stack(carried).put_at(cursor, 0);
        world.flush();
        assert_eq!(hover(&mut app, 1), None);
    }

    #[test]
    fn the_hover_delay_starts_again_after_a_frame_without_the_menu_screen() {
        let (mut app, player) = chest_app();
        assert_eq!(hover(&mut app, 1).as_deref(), Some("Stone"));
        let menu = open_menu(&mut app, player);
        app.world_mut().entity_mut(menu).remove::<ContainerScreen>();
        frame(&mut app);
        app.world_mut().entity_mut(menu).insert(ContainerScreen);
        frame(&mut app);
        assert_eq!(shown_lines(&app), Vec::<String>::new());
        frame(&mut app);
        assert_eq!(shown_lines(&app), ["Stone"]);
    }

    #[test]
    fn a_weapon_adds_the_attack_base_of_the_local_player() {
        let (mut app, player) = chest_app();
        let sword = stack(app.world().resource::<ItemTable>(), "minecraft:iron_sword");
        let mut instances = AttributeInstances::new(attribute_bases(EntityType::Player).unwrap());
        let _ = instances.apply(Attribute::AttackDamage, &InstanceEdit::SetBase(3.0));
        let world = app.world_mut();
        let chest = world.get::<Menus>(player).unwrap().open().unwrap();
        let first = MenuLayout::of(MenuType::Generic9x3)
            .unwrap()
            .entry(0)
            .unwrap();
        let chest = world
            .get::<MenuParts>(chest)
            .unwrap()
            .slot(first)
            .unwrap()
            .holder;
        world.entity_mut(player).insert(instances);
        world.commands().spawn_stack(sword).put_at(chest, 3);
        world.flush();
        hover(&mut app, 3);
        assert!(
            shown_lines(&app).contains(&String::from(" 8 Attack Damage")),
            "{:?}",
            shown_lines(&app)
        );
    }

    #[test]
    fn a_steady_hover_frame_allocates_nothing() {
        let (mut app, _) = chest_app();
        assert_eq!(hover(&mut app, 0).as_deref(), Some("Rock"));
        let world = app.world_mut();
        let system = world.register_system(request_menu_item_tooltip);
        let mut tooltips = world.query::<&mut Tooltip>();
        let mut run = |world: &mut World| {
            for mut tooltip in tooltips.iter_mut(world) {
                tooltip.clear();
            }
            world
                .resource_mut::<Time<Real>>()
                .update_with_duration(Duration::from_millis(5));
            world.run_system(system).unwrap();
        };
        run(world);
        run(world);
        let before = mcrs_test_alloc::allocations();
        run(world);
        let allocations = mcrs_test_alloc::allocations() - before;
        assert_eq!(
            allocations, 0,
            "the hovered entry and its stack did not change"
        );
        assert_eq!(shown_lines(&app).first().map(String::as_str), Some("Rock"));
    }
}

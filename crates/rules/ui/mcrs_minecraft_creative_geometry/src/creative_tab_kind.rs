use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_menu_geometry::BackgroundPart;
use mcrs_minecraft_menu_geometry::SheetSize;
use mcrs_minecraft_menu_geometry::TextureRect;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::rl;

pub(crate) const WINDOW_WIDTH: i32 = 195;
pub(crate) const WINDOW_HEIGHT: i32 = 136;
const ITEMS: ResourceLocation<'static> =
    rl!("minecraft:textures/gui/container/creative_inventory/tab_items.png");
const ITEM_SEARCH: ResourceLocation<'static> =
    rl!("minecraft:textures/gui/container/creative_inventory/tab_item_search.png");
const INVENTORY: ResourceLocation<'static> =
    rl!("minecraft:textures/gui/container/creative_inventory/tab_inventory.png");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CreativeTabKind {
    Items,
    SavedHotbars,
    Search,
    SurvivalInventory,
}

impl CreativeTabKind {
    #[must_use]
    pub const fn has_title(self) -> bool {
        !matches!(self, Self::SurvivalInventory)
    }

    #[must_use]
    pub(crate) const fn has_scroll_bar(self) -> bool {
        !matches!(self, Self::SurvivalInventory)
    }

    #[must_use]
    pub const fn background(self) -> BackgroundPart {
        let texture = match self {
            Self::Search => ITEM_SEARCH,
            Self::SurvivalInventory => INVENTORY,
            Self::Items | Self::SavedHotbars => ITEMS,
        };
        BackgroundPart::new(
            texture,
            TextureRect::new(0, 0, WINDOW_WIDTH, WINDOW_HEIGHT),
            GuiPoint::new(0, 0),
            SheetSize::CONTAINER,
        )
    }

    pub fn backgrounds() -> impl Iterator<Item = BackgroundPart> {
        [Self::Items, Self::Search, Self::SurvivalInventory]
            .into_iter()
            .map(Self::background)
    }
}

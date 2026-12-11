#![no_std]

extern crate alloc;

mod backdrop;
mod backdrop_inset;
mod chat_key;
mod escape_rule;
mod gui_fade;
mod gui_screen_plugin;
mod hides_hud;
mod screen_entry;
mod screen_stack;
mod screen_systems;
mod shows_figure;
mod top_screen;
mod world_pause;
mod world_shown;

pub use backdrop::Backdrop;
pub use backdrop_inset::BackdropInset;
pub use chat_key::CHAT_KEY;
pub use escape_rule::EscapeRule;
pub use gui_fade::GuiFade;
pub use gui_screen_plugin::GuiScreenPlugin;
pub use gui_screen_plugin::close_top_screen;
pub use hides_hud::HidesHud;
pub use screen_entry::ScreenEntry;
pub use screen_entry::ScreenReplace;
pub use screen_entry::despawn_without_entry;
pub use screen_stack::ScreenStack;
pub use screen_systems::{FigurePlacementSystems, InventoryClickSystems};
pub use shows_figure::FigurePlacement;
pub use shows_figure::ShowsFigure;
pub use top_screen::TopScreen;
pub use world_pause::WorldPause;
pub use world_shown::WorldShown;

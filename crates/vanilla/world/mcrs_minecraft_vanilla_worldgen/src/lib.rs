mod saved_monuments;
mod template_asset;
mod template_handle;
mod world_gen_plugin;
mod worldgen_registries_plugin;
mod write_templates;

pub use template_asset::{TemplateAsset, WorldgenAssetsPlugin};
pub use template_handle::template_handle;
pub use world_gen_plugin::WorldGenPlugin;
pub use worldgen_registries_plugin::WorldgenRegistriesPlugin;

#![cfg(test)]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "test input is written as JSON"
)]

mod block {
    mod definition_reports;
    mod occlusion_shade;
}
mod common;
mod game_registries {
    mod broken_packs;
    mod census;
    mod data_pack_stack;
    mod item_hover;
    pub(crate) mod loaded_registries;
    mod received;
    mod registry_values;
    mod show_item;
    mod sound_sets;
    mod tag_pipeline;
    mod world_registry_ids;
}
mod item_registries {
    mod item_corpus;
    mod registry_names;
}
mod world_preset {
    mod dimension_list;
}
mod worldgen_builtin {
    mod static_registry_order;
}

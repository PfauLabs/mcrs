use mcrs_minecraft_resource::{ResourceLocation, rl};

pub const ASK_SERVER: ResourceLocation<'static> = rl!("minecraft:ask_server");
pub const AVAILABLE_SOUNDS: ResourceLocation<'static> = rl!("minecraft:available_sounds");
pub const SUMMONABLE_ENTITIES: ResourceLocation<'static> = rl!("minecraft:summonable_entities");
pub const POST_EFFECTS: ResourceLocation<'static> = rl!("minecraft:post_effects");
pub const LITERAL: ResourceLocation<'static> = rl!("minecraft:literal");

pub const ENTRIES: &[ResourceLocation<'static>] = &[
    ASK_SERVER,
    AVAILABLE_SOUNDS,
    SUMMONABLE_ENTITIES,
    POST_EFFECTS,
    LITERAL,
];

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_translation_rules::drop_effects;

const ENTITY: &str = "entity";
const SOURCE_ONLY_TARGETS: [&str; 2] = ["target_entity", "interacting_entity"];

pub(crate) fn down(body: &mut NbtTag) -> u64 {
    drop_effects(
        body,
        |_| false,
        |field, target| field == ENTITY && SOURCE_ONLY_TARGETS.contains(&target),
    )
}

use mcrs_minecraft_protocol::PROTOCOL_1_21_11;

pub(crate) fn newer_protocol() -> i32 {
    PROTOCOL_1_21_11
}

pub(crate) fn source_only_sound(key: &str) -> bool {
    mcrs_minecraft_protocol_translation_core::source_only_sound(newer_protocol(), key)
}

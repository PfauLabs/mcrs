use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_776, DATA_COMPONENT_TYPE_777, DataComponentType,
};

pub(crate) fn older_id(key: DataComponentType) -> u16 {
    DATA_COMPONENT_TYPE_776
        .id_u16(key)
        .expect("the component exists in the older protocol")
}

pub(crate) fn newer_id(key: DataComponentType) -> u16 {
    DATA_COMPONENT_TYPE_777
        .id_u16(key)
        .expect("the component exists in the newer protocol")
}

pub(crate) fn retired(id: u32) -> u16 {
    u16::try_from(id).expect("a component id fits 16 bits")
}

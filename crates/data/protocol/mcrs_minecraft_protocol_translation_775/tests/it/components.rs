use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_775, DATA_COMPONENT_TYPE_776, DataComponentType,
};

pub(crate) fn older_id(key: DataComponentType) -> u16 {
    DATA_COMPONENT_TYPE_775
        .id_u16(key)
        .expect("the component exists in the older protocol")
}

pub(crate) fn newer_id(key: DataComponentType) -> u16 {
    DATA_COMPONENT_TYPE_776
        .id_u16(key)
        .expect("the component exists in the newer protocol")
}

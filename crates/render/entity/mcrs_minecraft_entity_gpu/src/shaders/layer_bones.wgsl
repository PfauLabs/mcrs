fn layer_bone_offset(state: StateRecord, layer: u32) -> u32 {
    let writer = bone_layer(state, layer);
    var offset = 0u;
    for (var before = 0u; before < writer; before = before + 1u) {
        if (writes_bones(state, before)) {
            offset = offset + model_bone_count(models[layer_model(state, before)]);
        }
    }
    return offset;
}

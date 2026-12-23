@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read_write> ticks: array<TickRecord>;
@group(0) @binding(3) var<storage, read_write> tick_of_record: array<u32>;
@group(0) @binding(4) var<storage, read> culls: array<CullRecord>;
@group(0) @binding(5) var<storage, read> states: array<StateRecord>;
@group(0) @binding(6) var<storage, read> inputs: array<f32>;
@group(0) @binding(8) var<uniform> models: array<ModelRecord, MODELS>;
@group(0) @binding(9) var<uniform> bones: array<BoneRecord, BONES>;
@group(0) @binding(10) var<storage, read> cuboids: array<CuboidRecord>;
@group(0) @binding(11) var<storage, read_write> visible: array<vec2<u32>>;
@group(0) @binding(12) var<storage, read_write> bone_matrices: array<vec4<f32>>;
@group(0) @binding(13) var<storage, read_write> instances: array<Instance>;
@group(0) @binding(14) var<storage, read_write> faces: array<vec2<u32>>;
@group(0) @binding(15) var<storage, read_write> counters: array<atomic<u32>>;
@group(0) @binding(16) var<storage, read_write> indirect: array<u32>;
@group(0) @binding(17) var<storage, read> scatter: array<ScatterEntry>;
@group(1) @binding(0) var hiz: texture_2d<f32>;
@group(0) @binding(19) var<uniform> variants: array<Variant, VARIANTS>;
@group(0) @binding(20) var<storage, read> cutout: array<u32>;
@group(0) @binding(21) var<storage, read_write> impostors: array<u32>;
@group(0) @binding(22) var<storage, read> impostor_pairs: array<u32>;
@group(0) @binding(24) var<storage, read_write> impostor_draws: array<ImpostorDraw>;
@group(0) @binding(25) var<storage, read> impostor_covers: array<vec4<f32>>;
@group(0) @binding(26) var<uniform> definitions: array<DefinitionRecord, DEFINITIONS>;
@group(0) @binding(27) var<storage, read_write> unsorted_visible: array<vec2<u32>>;

struct ScatterEntry {
    slot: u32,
    tick: u32,
    record: TickRecord,
}

const WORKGROUP: u32 = 64u;
const SCATTER_FRESH: u32 = 0x80000000u;
const DEFINITIONS: u32 = #{DEFINITIONS}u;
const ARRAYS: u32 = #{ARRAYS}u;
const VARIANTS: u32 = #{VARIANTS}u;
const MODELS: u32 = #{MODELS}u;
const BONES: u32 = #{BONES}u;
const FIRST_COVER: u32 = #{FIRST_COVER}u;
const COUNTER_BONES: u32 = 0u;
const COUNTER_FULL_RIGS: u32 = 1u;
const COUNTER_FACES: u32 = 2u;
const COUNTER_DROPPED: u32 = 10u;
const COUNTER_IMPOSTORS: u32 = 11u;
const COUNTER_CUTOUT_IMPOSTORS: u32 = 12u;
const COUNTER_SMALL_IMPOSTORS: u32 = 13u;
const COUNTER_CUTOUT_FACES: u32 = 14u;
const COUNTER_REFUSED: u32 = 22u;
const COUNTER_RESERVED_FACES: u32 = 23u;
const COUNTER_FACE_REGIONS: u32 = 24u;
const COUNTER_VISIBLE: u32 = 33u;
const COUNTER_VISIBLE_BASE: u32 = COUNTER_VISIBLE + DEFINITIONS;
const COUNTER_VISIBLE_CURSOR: u32 = COUNTER_VISIBLE_BASE + DEFINITIONS;
const NO_IMPOSTOR: u32 = 0xffffffffu;

fn current_tick(slot: u32) -> u32 {
    return 2u * slot;
}

fn previous_tick(slot: u32) -> u32 {
    return 2u * slot + 1u;
}

@compute @workgroup_size(64)
fn scatter_ticks(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= frame.scatter_count) {
        return;
    }
    let entry = scatter[id.x];
    let fresh = (entry.tick & SCATTER_FRESH) != 0u;
    if (fresh) {
        ticks[previous_tick(entry.slot)] = entry.record;
    } else {
        ticks[previous_tick(entry.slot)] = ticks[current_tick(entry.slot)];
    }
    ticks[current_tick(entry.slot)] = entry.record;
    tick_of_record[entry.slot] = entry.tick & ~SCATTER_FRESH;
}

var<workgroup> group_bones: atomic<u32>;
var<workgroup> group_bones_base: u32;
var<workgroup> group_faces_reserved: atomic<u32>;
var<workgroup> group_faces_reserved_base: u32;
var<workgroup> group_region_faces: array<atomic<u32>, 8>;
var<workgroup> group_visible: atomic<u32>;
var<workgroup> group_visible_base: u32;
var<workgroup> group_impostors: atomic<u32>;
var<workgroup> group_impostors_base: u32;

fn texture_array_of(state: StateRecord, layer: u32) -> u32 {
    return min(variants[layer_word(state, layer) >> 16u].array_layer >> 16u, ARRAYS - 1u);
}

fn layer_face_count(state: StateRecord, layer: u32) -> u32 {
    if ((layer_mask(state) & (1u << layer)) == 0u) {
        return 0u;
    }
    return model_face_count(models[layer_model(state, layer)]);
}

fn impostor_ready(state: StateRecord) -> bool {
    let mask = layer_mask(state);
    for (var layer = 0u; layer < 4u; layer = layer + 1u) {
        if ((mask & (1u << layer)) == 0u) {
            continue;
        }
        let word = layer_word(state, layer);
        let variant = word >> 16u;
        let at = (word & 0xffffu) * VARIANTS + variant;
        if (variant >= VARIANTS || at >= arrayLength(&impostor_pairs)) {
            return false;
        }
        let pair = impostor_pairs[at];
        if (pair == NO_IMPOSTOR || (pair >> 16u) != hidden_bones(state, layer)) {
            return false;
        }
    }
    return mask != 0u;
}

fn sphere_in_frustum(centre: vec3<f32>, radius: f32) -> bool {
    for (var i = 0u; i < 5u; i = i + 1u) {
        if (sphere_outside(frame.frustum[i], centre, radius)) {
            return false;
        }
    }
    return true;
}

fn sphere_hidden(centre: vec3<f32>, radius: f32) -> bool {
    if (frame.hiz_levels == 0u) {
        return false;
    }
    var footprint = empty_footprint();
    for (var corner = 0u; corner < 8u; corner = corner + 1u) {
        let offset = vec3<f32>(
            select(-radius, radius, (corner & 1u) != 0u),
            select(-radius, radius, (corner & 2u) != 0u),
            select(-radius, radius, (corner & 4u) != 0u),
        );
        cover(&footprint, frame.clip_from_relative, centre + offset);
    }
    return occluded(hiz, frame.viewport, frame.hiz_levels, footprint);
}

@compute @workgroup_size(64)
fn cull(
    @builtin(workgroup_id) workgroup: vec3<u32>,
    @builtin(num_workgroups) grid: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    var first = workgroup.x * WORKGROUP;
    loop {
        if (first >= frame.slot_count) {
            break;
        }
        if (local == 0u) {
            atomicStore(&group_bones, 0u);
            atomicStore(&group_faces_reserved, 0u);
            atomicStore(&group_visible, 0u);
            atomicStore(&group_impostors, 0u);
        }
        if (local < ARRAYS) {
            atomicStore(&group_region_faces[local], 0u);
        }
        workgroupBarrier();
        let slot = first + local;
        var keep = false;
        var ready = false;
        var impostor = false;
        var definition = 0u;
        var bone_count = 0u;
        var face_count = 0u;
        var layer_faces = vec4<u32>(0u);
        if (slot < frame.slot_count) {
            let record = culls[slot];
            let flags = record.radius_flags >> 16u;
            let in_view = ((flags >> CULL_VIEWS_SHIFT) & frame.view) != 0u;
            if ((flags & CULL_VALID) != 0u && in_view) {
                let radius = unpack2x16float(record.radius_flags & 0xffffu).x + 0.8660254;
                let centre = relative_block(record.bx, record.by, record.bz) + vec3<f32>(0.5);
                keep = sphere_in_frustum(centre, radius) && !sphere_hidden(centre, radius);
                if (keep) {
                    let state = states[slot];
                    definition = state_definition(state);
                    for (var layer = 0u; layer < 4u; layer = layer + 1u) {
                        if (writes_bones(state, layer)) {
                            bone_count = bone_count + model_bone_count(models[layer_model(state, layer)]);
                        }
                    }
                    keep = definition < DEFINITIONS && bone_count != 0u;
                    if (keep) {
                        ready = (flags & CULL_FULL_RIG_ONLY) == 0u && impostor_ready(state);
                        let size = definitions[definition];
                        let baby = select(1.0, size.baby_scale, (state.flags & STATE_BABY) != 0u);
                        let scale = unpack2x16float(state.light_scale >> 16u).x;
                        let distance = max(length(centre - frame.camera_offset), 1e-3);
                        let height = size.box_height * baby * scale * frame.projection_scale / distance;
                        impostor = ready && height < frame.height_threshold;
                    }
                }
            }
        }
        let full = keep && !impostor;
        var bone_offset = 0u;
        var face_offset = 0u;
        if (full) {
            let state = states[slot];
            for (var layer = 0u; layer < 4u; layer = layer + 1u) {
                layer_faces[layer] = layer_face_count(state, layer);
                face_count = face_count + layer_faces[layer];
            }
            bone_offset = atomicAdd(&group_bones, bone_count);
            face_offset = atomicAdd(&group_faces_reserved, face_count);
        }
        workgroupBarrier();
        if (local == 0u) {
            group_bones_base = atomicAdd(&counters[COUNTER_BONES], atomicLoad(&group_bones));
            group_faces_reserved_base =
                atomicAdd(&counters[COUNTER_RESERVED_FACES], atomicLoad(&group_faces_reserved));
        }
        workgroupBarrier();
        let first_bone = group_bones_base + bone_offset;
        let first_face = group_faces_reserved_base + face_offset;
        let fits = full
            && first_bone + bone_count <= frame.bone_capacity
            && first_face + face_count <= frame.face_capacity;
        var visible_offset = 0u;
        if (fits) {
            visible_offset = atomicAdd(&group_visible, 1u);
            let state = states[slot];
            for (var layer = 0u; layer < 4u; layer = layer + 1u) {
                let count = layer_faces[layer];
                if (count != 0u) {
                    atomicAdd(&group_region_faces[texture_array_of(state, layer)], count);
                }
            }
        }
        workgroupBarrier();
        if (local == 0u) {
            group_visible_base = atomicAdd(&counters[COUNTER_FULL_RIGS], atomicLoad(&group_visible));
        }
        if (local < ARRAYS) {
            let count = atomicLoad(&group_region_faces[local]);
            if (count != 0u) {
                atomicAdd(&counters[COUNTER_FACE_REGIONS + local + 1u], count);
            }
        }
        workgroupBarrier();
        if (full) {
            let index = group_visible_base + visible_offset;
            if (fits && index < frame.visible_capacity) {
                unsorted_visible[index] = vec2<u32>(slot, first_bone);
                atomicAdd(&counters[COUNTER_VISIBLE + definition], 1u);
            } else {
                atomicAdd(&counters[COUNTER_REFUSED], 1u);
                if (ready) {
                    impostor = true;
                } else {
                    atomicAdd(&counters[COUNTER_DROPPED], 1u);
                }
            }
        }
        var impostor_offset = 0u;
        if (impostor) {
            impostor_offset = atomicAdd(&group_impostors, 1u);
        }
        workgroupBarrier();
        if (local == 0u) {
            group_impostors_base = atomicAdd(&counters[COUNTER_IMPOSTORS], atomicLoad(&group_impostors));
        }
        workgroupBarrier();
        if (impostor) {
            let at = group_impostors_base + impostor_offset;
            if (at < arrayLength(&impostors)) {
                impostors[at] = slot;
            }
        }
        first = first + grid.x * WORKGROUP;
        workgroupBarrier();
    }
}

@compute @workgroup_size(1)
fn dispatch_args() {
    let full_rigs = min(atomicLoad(&counters[COUNTER_FULL_RIGS]), frame.visible_capacity);
    atomicStore(&counters[COUNTER_FULL_RIGS], full_rigs);
    let bucket = DEFINITIONS * 6u + ARRAYS * 8u + 12u;
    indirect[bucket] = (full_rigs + WORKGROUP - 1u) / WORKGROUP;
    indirect[bucket + 1u] = 1u;
    indirect[bucket + 2u] = 1u;
    var base = 0u;
    for (var definition = 0u; definition < DEFINITIONS; definition = definition + 1u) {
        let count = atomicLoad(&counters[COUNTER_VISIBLE + definition]);
        atomicStore(&counters[COUNTER_VISIBLE_BASE + definition], base);
        atomicStore(&counters[COUNTER_VISIBLE_CURSOR + definition], base);
        base = base + count;
        indirect[definition * 3u] = (count + WORKGROUP - 1u) / WORKGROUP;
        indirect[definition * 3u + 1u] = 1u;
        indirect[definition * 3u + 2u] = 1u;
        let lanes = count * definitions[definition].expand_lanes;
        let expand = DEFINITIONS * 3u + definition * 3u;
        indirect[expand] = min((lanes + WORKGROUP - 1u) / WORKGROUP, 65535u);
        indirect[expand + 1u] = 1u;
        indirect[expand + 2u] = 1u;
    }
    for (var layer_array = 0u; layer_array < ARRAYS; layer_array = layer_array + 1u) {
        let first = atomicLoad(&counters[COUNTER_FACE_REGIONS + layer_array]);
        atomicAdd(&counters[COUNTER_FACE_REGIONS + layer_array + 1u], first);
    }
}

@compute @workgroup_size(64)
fn bucket_visible(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= atomicLoad(&counters[COUNTER_FULL_RIGS])) {
        return;
    }
    let entry = unsorted_visible[id.x];
    let definition = state_definition(states[entry.x]);
    visible[atomicAdd(&counters[COUNTER_VISIBLE_CURSOR + definition], 1u)] = entry;
}

@compute @workgroup_size(1)
fn draw_args() {
    for (var layer_array = 0u; layer_array < ARRAYS; layer_array = layer_array + 1u) {
        let count = atomicLoad(&counters[COUNTER_FACES + layer_array]);
        let draw = DEFINITIONS * 6u + layer_array * 4u;
        indirect[draw] = 4u;
        indirect[draw + 1u] = count;
        indirect[draw + 2u] = atomicLoad(&counters[COUNTER_FACE_REGIONS + layer_array]) * 4u;
        indirect[draw + 3u] = 0u;
        let cutout = atomicLoad(&counters[COUNTER_CUTOUT_FACES + layer_array]);
        let region_end = atomicLoad(&counters[COUNTER_FACE_REGIONS + layer_array + 1u]);
        let cutout_draw = DEFINITIONS * 6u + ARRAYS * 4u + 12u + layer_array * 4u;
        indirect[cutout_draw] = 4u;
        indirect[cutout_draw + 1u] = cutout;
        indirect[cutout_draw + 2u] = (region_end - cutout) * 4u;
        indirect[cutout_draw + 3u] = 0u;
    }
    let impostor_draw = DEFINITIONS * 6u + ARRAYS * 4u;
    let impostors = min(atomicLoad(&counters[COUNTER_IMPOSTORS]), frame.slot_count);
    indirect[impostor_draw] = impostors * 6u;
    indirect[impostor_draw + 1u] = 1u;
    indirect[impostor_draw + 2u] = 0u;
    indirect[impostor_draw + 3u] = 0u;
    indirect[impostor_draw + 4u] = min((impostors + WORKGROUP - 1u) / WORKGROUP, 65535u);
    indirect[impostor_draw + 5u] = 1u;
    indirect[impostor_draw + 6u] = 1u;
}

@compute @workgroup_size(1)
fn impostor_draw_args() {
    let impostor_draw = DEFINITIONS * 6u + ARRAYS * 4u;
    indirect[impostor_draw] = atomicLoad(&counters[COUNTER_CUTOUT_IMPOSTORS]) * 6u;
    let small = atomicLoad(&counters[COUNTER_SMALL_IMPOSTORS]);
    let small_draw = impostor_draw + 8u;
    indirect[small_draw] = small * 6u;
    indirect[small_draw + 1u] = 1u;
    indirect[small_draw + 2u] = (frame.slot_count - small) * 6u;
    indirect[small_draw + 3u] = 0u;
}

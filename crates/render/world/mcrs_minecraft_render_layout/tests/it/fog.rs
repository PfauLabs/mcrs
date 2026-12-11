use mcrs_minecraft_render_fixtures::TestGpu;
use wgpu::{
    BufferDescriptor, BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor,
    ComputePipelineDescriptor, MapMode, PipelineCompilationOptions, PollType,
    ShaderModuleDescriptor, ShaderSource,
};

struct FogCase {
    offset: [f32; 3],
    environmental: [f32; 2],
    render_distance: [f32; 2],
    value: f32,
}

const NOON: [[f32; 2]; 2] = [[0.0, 1024.0], [172.8, 192.0]];
const NO_FOG: [f32; 2] = [f32::MAX, f32::MAX];

const fn fog_case(offset: [f32; 3], ramps: [[f32; 2]; 2], value: f32) -> FogCase {
    FogCase {
        offset,
        environmental: ramps[0],
        render_distance: ramps[1],
        value,
    }
}

const FOG_CASES: [FogCase; 7] = [
    fog_case([180.0, 0.0, 0.0], NOON, 0.375),
    fog_case([100.0, -20.0, 50.0], NOON, 0.110916),
    fog_case([150.0, -100.0, 0.0], NOON, 0.176052),
    fog_case([0.0, -200.0, 0.0], NOON, 1.0),
    fog_case([1.0e6, 3.0e5, -2.0e6], [NO_FOG, NO_FOG], 0.0),
    fog_case([0.0, 0.0, 10.0], [NO_FOG, [10.0, 10.0]], 0.0),
    fog_case([0.0, 0.0, 10.5], [NO_FOG, [10.0, 4.0]], 1.0),
];

const FOG_KERNEL: &str = "
@group(0) @binding(0) var<storage, read> cases: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> values: array<f32>;

@compute @workgroup_size(1)
fn fog_value_kernel(@builtin(global_invocation_id) id: vec3<u32>) {
    let ramps = cases[id.x * 2u + 1u];
    values[id.x] = fog_value(cases[id.x * 2u].xyz, ramps.xy, ramps.zw);
}
";

struct ImprovedCase {
    values: [f32; 2],
    cloud: [f32; 4],
    cloud_behind: bool,
    pixel: [f32; 3],
}

const FACE: [f32; 3] = [0.4, 0.5, 0.1];
const NOON_FOG: [f32; 3] = [0.711644, 0.818954, 1.0];
const SKY_BYTES: [f32; 3] = [155.0 / 255.0, 191.0 / 255.0, 1.0];
const NO_CLOUD: [f32; 4] = [0.0; 4];
const CLOUD: [f32; 4] = [0.6, 0.6, 0.6, 0.6];
const AT_180: [f32; 2] = [0.178206, 0.375];
const AT_192: [f32; 2] = [0.178206, 1.0];
const RAIN_AT_10: [f32; 2] = [0.183190, 0.0];
const NO_CLOUD_PIXEL: [f32; 3] = [0.502270, 0.609773, 0.4375];

const fn improved_case(
    values: [f32; 2],
    cloud: [f32; 4],
    cloud_behind: bool,
    pixel: [f32; 3],
) -> ImprovedCase {
    ImprovedCase {
        values,
        cloud,
        cloud_behind,
        pixel,
    }
}

fn plain_fog_mix(value: f32) -> [f32; 3] {
    std::array::from_fn(|channel| FACE[channel] + value * (NOON_FOG[channel] - FACE[channel]))
}

const IMPROVED_KERNEL: &str = "
@group(0) @binding(0) var<storage, read> cases: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> pixels: array<vec4<f32>>;

@compute @workgroup_size(1)
fn improved_fog(@builtin(global_invocation_id) id: vec3<u32>) {
    let face = cases[id.x * 5u];
    let fog = cases[id.x * 5u + 1u];
    let color = cases[id.x * 5u + 2u].rgb;
    let sky = cases[id.x * 5u + 3u].rgb;
    let cloud = cases[id.x * 5u + 4u];
    pixels[id.x] = vec4<f32>(improved_fog_mix(face.rgb, fog.xy, color, sky, cloud, fog.z > 0.5), 1.0);
}
";

const CLOUD_OVER_CASES: [[f32; 6]; 2] = [
    [0.2, 0.5, 0.5, 0.4, 0.0, 0.6],
    [0.2, 0.5, 0.5, 0.4, 0.7, 0.2],
];

const CLOUD_OVER_KERNEL: &str = "
@group(0) @binding(0) var<storage, read> cases: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> values: array<f32>;

@compute @workgroup_size(1)
fn cloud_over_kernel(@builtin(global_invocation_id) id: vec3<u32>) {
    let row = cases[id.x * 2u];
    let depths = cases[id.x * 2u + 1u];
    values[id.x] = cloud_over(vec3<f32>(row.x), vec4<f32>(vec3<f32>(row.y), row.z), depths.x, depths.y).r;
}
";

fn fog_values(gpu: &TestGpu) -> Vec<f32> {
    let cases: Vec<f32> = FOG_CASES
        .iter()
        .flat_map(|case| {
            [
                case.offset[0],
                case.offset[1],
                case.offset[2],
                0.0,
                case.environmental[0],
                case.environmental[1],
                case.render_distance[0],
                case.render_distance[1],
            ]
        })
        .collect();
    fog_kernel(
        gpu,
        FOG_KERNEL,
        "fog_value_kernel",
        &cases,
        FOG_CASES.len(),
        1,
    )
}

fn improved_pixels(gpu: &TestGpu, cases: &[ImprovedCase]) -> Vec<[f32; 4]> {
    let inputs: Vec<f32> = cases
        .iter()
        .flat_map(|case| {
            let behind = if case.cloud_behind { 1.0 } else { 0.0 };
            [
                FACE[0],
                FACE[1],
                FACE[2],
                0.0,
                case.values[0],
                case.values[1],
                behind,
                0.0,
                NOON_FOG[0],
                NOON_FOG[1],
                NOON_FOG[2],
                0.0,
                SKY_BYTES[0],
                SKY_BYTES[1],
                SKY_BYTES[2],
                0.0,
            ]
            .into_iter()
            .chain(case.cloud)
        })
        .collect();
    let pixels = fog_kernel(
        gpu,
        IMPROVED_KERNEL,
        "improved_fog",
        &inputs,
        cases.len(),
        4,
    );
    let (pixels, _) = pixels.as_chunks::<4>();
    pixels.to_vec()
}

fn cloud_over_values(gpu: &TestGpu) -> Vec<f32> {
    let inputs: Vec<f32> = CLOUD_OVER_CASES
        .iter()
        .flat_map(|&[m, cl, ca, cloud_depth, depth, _]| {
            [m, cl, ca, 0.0, cloud_depth, depth, 0.0, 0.0]
        })
        .collect();
    let cases = CLOUD_OVER_CASES.len();
    fog_kernel(
        gpu,
        CLOUD_OVER_KERNEL,
        "cloud_over_kernel",
        &inputs,
        cases,
        1,
    )
}

fn fog_kernel(
    gpu: &TestGpu,
    kernel: &str,
    entry: &str,
    inputs: &[f32],
    invocations: usize,
    width: usize,
) -> Vec<f32> {
    let source = format!(
        "{}{kernel}",
        include_str!("../../src/shaders/include/fog.wesl")
    );
    let module = gpu.device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(source.into()),
    });
    let pipeline = gpu
        .device
        .create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some(entry),
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        });
    let cases = gpu.buffer(bytemuck::cast_slice(inputs), BufferUsages::STORAGE);
    let values = gpu.buffer(
        &vec![0; invocations * width * 4],
        BufferUsages::STORAGE | BufferUsages::COPY_SRC,
    );
    let read = gpu.device.create_buffer(&BufferDescriptor {
        label: None,
        size: values.size(),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = gpu.bind(&pipeline, 0, &[(0, &cases), (1, &values)]);
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(invocations as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&values, 0, &read, 0, values.size());
    gpu.queue.submit([encoder.finish()]);
    read.slice(..).map_async(MapMode::Read, |_| {});
    gpu.device.poll(PollType::wait_indefinitely()).unwrap();
    let values: Vec<f32> =
        bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
    read.unmap();
    values
}

#[test]
fn the_fog_value_of_an_offset_is_the_larger_of_its_two_ramps() {
    let Some(gpu) = TestGpu::new("render tests") else {
        panic!("no adapter");
    };
    let values = fog_values(&gpu);
    let wrong: Vec<([f32; 3], f32, f32)> = FOG_CASES
        .iter()
        .zip(values)
        .filter(|(case, value)| !value.is_finite() || (value - case.value).abs() > 1e-5)
        .map(|(case, value)| (case.offset, case.value, value))
        .collect();
    assert!(
        wrong.is_empty(),
        "(offset, fog value of the rule, fog value of the shader): {wrong:?}"
    );
}

#[test]
fn improved_transparency_fades_the_far_face_into_the_sky_and_the_clouds_behind_it() {
    let Some(gpu) = TestGpu::new("render tests") else {
        panic!("no adapter");
    };
    let cloud_behind_at_192 = [0.843137, 0.899608, 1.0];
    let cases = [
        improved_case(AT_180, NO_CLOUD, false, NO_CLOUD_PIXEL),
        improved_case(AT_180, CLOUD, true, [0.535358, 0.630950, 0.4375]),
        improved_case(AT_180, CLOUD, false, NO_CLOUD_PIXEL),
        improved_case(AT_192, NO_CLOUD, false, SKY_BYTES),
        improved_case(AT_192, CLOUD, true, cloud_behind_at_192),
        improved_case(RAIN_AT_10, CLOUD, true, plain_fog_mix(RAIN_AT_10[0])),
    ];
    let pixels = improved_pixels(&gpu, &cases);
    let wrong: Vec<([f32; 2], bool, [f32; 3], [f32; 4])> = cases
        .iter()
        .zip(pixels)
        .filter(|(case, pixel)| {
            case.pixel
                .iter()
                .zip(pixel)
                .any(|(expected, actual)| !actual.is_finite() || (expected - actual).abs() > 1e-4)
        })
        .map(|(case, pixel)| (case.values, case.cloud_behind, case.pixel, pixel))
        .collect();
    assert!(
        wrong.is_empty(),
        "(fog values, cloud behind, pixel of the rule, pixel of the shader): {wrong:?}"
    );
}

#[test]
fn the_cloud_image_goes_over_the_pixel_in_image_values_unless_a_face_is_nearer() {
    let Some(gpu) = TestGpu::new("render tests") else {
        panic!("no adapter");
    };
    let values = cloud_over_values(&gpu);
    let wrong: Vec<([f32; 6], f32)> = CLOUD_OVER_CASES
        .into_iter()
        .zip(values)
        .filter(|(case, value)| !value.is_finite() || (value - case[5]).abs() > 1e-5)
        .collect();
    assert!(wrong.is_empty(), "(case, value of the shader): {wrong:?}");
}

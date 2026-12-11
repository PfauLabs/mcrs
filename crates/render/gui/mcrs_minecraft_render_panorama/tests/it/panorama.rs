use std::path::Path;

use mcrs_minecraft_render_fixtures::{ShaderPackage, ShaderSources, TestGpu};
use mcrs_minecraft_render_panorama::CUBE_FACES;
use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wesl::CompileOptions;
use wesl::syntax::{ModulePath, PathOrigin};
use wgpu::{
    BindGroupDescriptor, BindGroupEntry, BindingResource, BufferUsages, Color, ColorTargetState,
    ColorWrites, CommandEncoderDescriptor, LoadOp, Operations, RenderPassColorAttachment,
    RenderPassDescriptor, SamplerDescriptor, StoreOp, TextureFormat, TextureUsages,
    TextureViewDescriptor, TextureViewDimension,
};

const FULLSCREEN: &str = "
struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn fullscreen(@builtin(vertex_index) index: u32) -> FullscreenVertexOutput {
    let uv = vec2<f32>(f32(index >> 1u), f32(index & 1u)) * 2.0;
    var out: FullscreenVertexOutput;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}
";

const ES_310_BUILTINS: [&str; 6] = [
    "bitfieldExtract",
    "bitfieldInsert",
    "bitfieldReverse",
    "bitCount",
    "findLSB",
    "findMSB",
];

const ENTRIES: [&str; 3] = ["panorama", "blur_horizontal", "blur_vertical"];

const SIDE: u32 = 2;

fn panorama_wgsl() -> Result<String, wesl::Error> {
    let packages = [
        ShaderPackage {
            name: "mcrs_minecraft_render_panorama",
            directory: Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
        },
        ShaderPackage {
            name: "mcrs_minecraft_render_frame",
            directory: Path::new(concat!(
                env!("MCRS_WORKSPACE_ROOT"),
                "/crates/render/world/mcrs_minecraft_render_frame/src"
            )),
        },
    ];
    let sources = ShaderSources {
        packages: &packages,
        constants: String::new(),
    };
    let options = CompileOptions {
        imports: true,
        condcomp: true,
        visibility: false,
        ..CompileOptions::default()
    };
    let main = ModulePath {
        origin: PathOrigin::Package("mcrs_minecraft_render_panorama".to_owned()),
        components: vec!["shaders".to_owned(), "panorama".to_owned()],
    };
    wesl::compile(&main, &options, &sources).map(|compiled| compiled.to_string())
}

#[test]
fn the_panorama_shader_compiles_with_each_entry_point_for_webgl2() {
    let module = naga::front::wgsl::parse_str(
        &panorama_wgsl().unwrap_or_else(|error| panic!("panorama: {error}")),
    )
    .unwrap_or_else(|error| panic!("panorama: {error}"));
    let info = Validator::new(ValidationFlags::all(), Capabilities::default())
        .validate(&module)
        .unwrap_or_else(|error| panic!("panorama: {error:?}"));
    for name in ENTRIES {
        assert!(
            module.entry_points.iter().any(|entry| entry.name == name),
            "the panorama shader has no entry point {name}"
        );
    }
    let options = glsl::Options {
        version: glsl::Version::Embedded {
            version: 300,
            is_webgl: true,
        },
        ..glsl::Options::default()
    };
    for entry in &module.entry_points {
        let pipeline = glsl::PipelineOptions {
            shader_stage: entry.stage,
            entry_point: entry.name.clone(),
            multiview: None,
        };
        let mut out = String::new();
        let written = glsl::Writer::new(
            &mut out,
            &module,
            &info,
            &options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .and_then(|mut writer| writer.write());
        if let Err(error) = written {
            panic!("panorama {} for WebGL2: {error}", entry.name);
        }
        for builtin in ES_310_BUILTINS {
            assert!(
                !out.contains(builtin),
                "panorama {} calls {builtin}, which WebGL2 does not have",
                entry.name
            );
        }
    }
}

fn texel(face: usize, column: u32, row: u32) -> [u8; 4] {
    [
        32 * face as u8 + 16,
        64 + 128 * column as u8,
        64 + 128 * row as u8,
        255,
    ]
}

fn pixels(
    gpu: &TestGpu,
    shader: String,
    [right, up, ahead]: [[f32; 3]; 3],
) -> Option<Vec<[u8; 4]>> {
    let vertex = gpu.module(FULLSCREEN.to_owned());
    let fragment = gpu.module(shader);
    let pipeline = gpu.fullscreen_pipeline(
        &vertex,
        &fragment,
        "panorama",
        ColorTargetState {
            format: TextureFormat::Rgba8Unorm,
            blend: None,
            write_mask: ColorWrites::ALL,
        },
    );
    let texels: Vec<u8> = CUBE_FACES
        .iter()
        .flat_map(|&face| {
            (0..SIDE)
                .flat_map(move |row| (0..SIDE).flat_map(move |column| texel(face, column, row)))
        })
        .collect();
    let cube = gpu.square_texture(6, SIDE, &texels, TextureUsages::TEXTURE_BINDING);
    let overlay = gpu.square_texture(1, 1, &[0; 4], TextureUsages::TEXTURE_BINDING);
    let column = |[x, y, z]: [f32; 3], scale: f32| [x * scale, y * scale, z * scale, 0.0];
    let ray = [
        column(right, 0.5),
        column(up, 0.5),
        column(ahead, 1.0),
        [0.0, 0.0, 0.0, 1.0],
    ];
    let ray = gpu.buffer(bytemuck::cast_slice(&ray), BufferUsages::UNIFORM);
    let cube_view = cube.create_view(&TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..Default::default()
    });
    let overlay_view = overlay.create_view(&TextureViewDescriptor::default());
    let nearest = gpu.device.create_sampler(&SamplerDescriptor::default());
    let group = gpu.device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: ray.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::TextureView(&cube_view),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::TextureView(&overlay_view),
            },
            BindGroupEntry {
                binding: 3,
                resource: BindingResource::Sampler(&nearest),
            },
        ],
    });
    let target = gpu.square_texture(
        1,
        SIDE,
        &[],
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
    );
    let target_view = target.create_view(&TextureViewDescriptor::default());
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    gpu.queue.submit([encoder.finish()]);
    gpu.read_pixels(&target)
}

#[test]
fn the_panorama_shows_each_face_upright_and_unmirrored_in_the_direction_it_looks() {
    let Some(gpu) = TestGpu::new("panorama tests") else {
        panic!("no adapter");
    };
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let neg = |[a, b, c]: [f32; 3]| [-a, -b, -c];
    let cases = [
        ([x, y, neg(z)], 0),
        ([z, y, x], 1),
        ([neg(x), y, z], 2),
        ([neg(z), y, neg(x)], 3),
        ([x, z, y], 4),
        ([x, neg(z), neg(y)], 5),
    ];
    for (frame, face) in cases {
        let shader = panorama_wgsl().unwrap_or_else(|error| panic!("panorama: {error}"));
        let Some(pixels) = pixels(&gpu, shader, frame) else {
            panic!("panorama: the frame did not render");
        };
        for (index, pixel) in pixels.iter().enumerate() {
            let (row, column) = (index as u32 / SIDE, index as u32 % SIDE);
            let expected = texel(face, column, row);
            assert!(
                pixel
                    .iter()
                    .zip(expected)
                    .all(|(&got, want)| got.abs_diff(want) <= 2),
                "face {face}, pixel {column}, {row}: {pixel:?}, expected {expected:?}"
            );
        }
    }
}

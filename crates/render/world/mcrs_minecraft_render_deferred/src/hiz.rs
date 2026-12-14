use bevy::prelude::*;
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, ViewQuery};
use bevy::render::view::ViewDepthStencilTexture;
use wgpu::ComputePassTimestampWrites;

use crate::hiz_bindings::{DepthPyramidEntries, HizDownEntries, HizFromDepthEntries};
use mcrs_minecraft_render_frame::RenderPath;

const THREADS: u32 = 8;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PyramidLevels(pub u32);

#[derive(Resource)]
pub struct Hiz {
    texture: Texture,
    levels: Vec<TextureView>,
    binds: Vec<BindGroup>,
    pyramid_layout: BindGroupLayoutDescriptor,
    group: BindGroup,
    depth: Option<TextureId>,
    from_depth_layout: BindGroupLayoutDescriptor,
    down_layout: BindGroupLayoutDescriptor,
    from_depth: CachedComputePipelineId,
    down: CachedComputePipelineId,
}

impl Hiz {
    fn new(
        device: &RenderDevice,
        asset_server: &AssetServer,
        pipeline_cache: &PipelineCache,
    ) -> Self {
        let from_depth_layout = HizFromDepthEntries::layout();
        let down_layout = HizDownEntries::layout();
        let shader =
            asset_server.load("embedded://mcrs_minecraft_render_deferred/shaders/hiz.wesl");
        let pipeline = |label: &str, layout: &BindGroupLayoutDescriptor, entry: &str| {
            pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(label.to_owned().into()),
                layout: vec![layout.clone()],
                shader: shader.clone(),
                entry_point: Some(entry.to_owned().into()),
                ..default()
            })
        };
        let from_depth = pipeline("hiz from depth", &from_depth_layout, "hiz_from_depth");
        let down = pipeline("hiz down", &down_layout, "hiz_down");
        let (texture, view, levels) = pyramid(UVec2::ONE, device);
        let pyramid_layout = DepthPyramidEntries::layout();
        let group = pyramid_group(&view, &pyramid_layout, device, pipeline_cache);
        Self {
            texture,
            levels,
            binds: Vec::new(),
            pyramid_layout,
            group,
            depth: None,
            from_depth_layout,
            down_layout,
            from_depth,
            down,
        }
    }

    pub fn levels(&self) -> u32 {
        self.levels.len() as u32
    }

    fn fit(
        &mut self,
        depth: &ViewDepthStencilTexture,
        device: &RenderDevice,
        pipeline_cache: &PipelineCache,
    ) {
        let wanted =
            UVec2::new(depth.texture().width(), depth.texture().height()).max(UVec2::splat(2)) / 2;
        let size = UVec2::new(self.texture.width(), self.texture.height());
        let rebuilt = wanted != size;
        if rebuilt {
            let (texture, view, levels) = pyramid(wanted, device);
            self.group = pyramid_group(&view, &self.pyramid_layout, device, pipeline_cache);
            self.texture = texture;
            self.levels = levels;
        }
        if rebuilt || self.depth != Some(depth.texture().id()) {
            self.depth = Some(depth.texture().id());
            let depth_view = depth.texture().create_view(&TextureViewDescriptor {
                label: Some("hiz depth"),
                aspect: TextureAspect::DepthOnly,
                ..default()
            });
            self.binds.clear();
            if let Some(finest) = self.levels.first() {
                self.binds.push(
                    device.create_bind_group(
                        "hiz from depth",
                        &pipeline_cache.get_bind_group_layout(&self.from_depth_layout),
                        &HizFromDepthEntries {
                            depth: &depth_view,
                            level_out: finest,
                        }
                        .entries(),
                    ),
                );
            }
            for (finer, level) in self.levels.iter().zip(self.levels.iter().skip(1)) {
                self.binds.push(
                    device.create_bind_group(
                        "hiz down",
                        &pipeline_cache.get_bind_group_layout(&self.down_layout),
                        &HizDownEntries {
                            level_out: level,
                            level_in: finer,
                        }
                        .entries(),
                    ),
                );
            }
        }
    }

    #[must_use]
    pub fn pyramid_layout() -> BindGroupLayoutDescriptor {
        DepthPyramidEntries::layout()
    }

    #[must_use]
    pub fn pyramid(&self) -> &wgpu::BindGroup {
        &self.group
    }

    pub fn bind(&self, pass: &mut ComputePass<'_>, index: u32) {
        pass.set_bind_group(index, &self.group, &[]);
    }

    pub fn bind_render<'a>(&'a self, pass: &mut TrackedRenderPass<'a>, index: usize) {
        pass.set_bind_group(index, &self.group, &[]);
    }

    pub fn build(
        &self,
        pipeline_cache: &PipelineCache,
        timestamps: Option<ComputePassTimestampWrites<'_>>,
        encoder: &mut CommandEncoder,
    ) {
        let (Some(from_depth), Some(down)) = (
            pipeline_cache.get_compute_pipeline(self.from_depth),
            pipeline_cache.get_compute_pipeline(self.down),
        ) else {
            return;
        };
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("hiz"),
            timestamp_writes: timestamps,
        });
        let mut size = UVec2::new(self.texture.width(), self.texture.height());
        for (level, bind) in self.binds.iter().enumerate() {
            pass.set_pipeline(if level == 0 { from_depth } else { down });
            pass.set_bind_group(0, bind, &[]);
            let groups =
                |extent: u32| extent / THREADS + u32::from(!extent.is_multiple_of(THREADS));
            pass.dispatch_workgroups(groups(size.x), groups(size.y), 1);
            size = (size / 2).max(UVec2::ONE);
        }
    }
}

pub(crate) fn init_hiz(
    mut commands: Commands,
    path: Res<RenderPath>,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    if path.is_full() {
        commands.insert_resource(Hiz::new(&device, &asset_server, &pipeline_cache));
    }
}

pub(crate) fn fit_hiz(
    view: ViewQuery<&ViewDepthStencilTexture>,
    If(mut hiz): If<ResMut<Hiz>>,
    device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
) {
    hiz.fit(view.into_inner(), &device, &pipeline_cache);
}

fn pyramid_group(
    view: &TextureView,
    layout: &BindGroupLayoutDescriptor,
    device: &RenderDevice,
    pipeline_cache: &PipelineCache,
) -> BindGroup {
    device.create_bind_group(
        "depth pyramid",
        &pipeline_cache.get_bind_group_layout(layout),
        &DepthPyramidEntries { pyramid: view }.entries(),
    )
}

fn pyramid(size: UVec2, device: &RenderDevice) -> (Texture, TextureView, Vec<TextureView>) {
    let mip_level_count = u32::BITS - size.max_element().leading_zeros();
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("hiz"),
        size: Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::R32Float,
        usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor {
        label: Some("hiz"),
        ..default()
    });
    let levels = (0..mip_level_count)
        .map(|level| {
            texture.create_view(&TextureViewDescriptor {
                label: Some("hiz level"),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..default()
            })
        })
        .collect();
    (texture, view, levels)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mcrs_minecraft_render_fixtures::{ShaderPackage, ShaderSources};
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    use wesl::CompileOptions;
    use wesl::syntax::{ModulePath, PathOrigin};

    use super::{HizDownEntries, HizFromDepthEntries};

    #[test]
    fn the_hiz_shader_compiles_with_the_bindings_of_its_layout() {
        let packages = [
            ShaderPackage {
                name: "mcrs_minecraft_render_deferred",
                directory: Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            },
            ShaderPackage {
                name: "mcrs_minecraft_render_layout",
                directory: Path::new(concat!(
                    env!("MCRS_WORKSPACE_ROOT"),
                    "/crates/render/world/mcrs_minecraft_render_layout/src"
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
            origin: PathOrigin::Package("mcrs_minecraft_render_deferred".to_owned()),
            components: vec!["shaders".to_owned(), "hiz".to_owned()],
        };
        let source = wesl::compile(&main, &options, &sources)
            .unwrap_or_else(|error| panic!("hiz: {error}"))
            .to_string();
        let module =
            naga::front::wgsl::parse_str(&source).unwrap_or_else(|error| panic!("hiz: {error}"));
        Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|error| panic!("hiz: {error:?}"));
        let mut bindings: Vec<(u32, u32)> = module
            .global_variables
            .iter()
            .filter_map(|(_, var)| var.binding.map(|binding| (binding.group, binding.binding)))
            .collect();
        bindings.sort_unstable();
        assert_eq!(
            bindings,
            [
                (0, HizFromDepthEntries::DEPTH),
                (0, HizFromDepthEntries::LEVEL_OUT),
                (0, HizDownEntries::LEVEL_IN),
            ]
        );
    }
}

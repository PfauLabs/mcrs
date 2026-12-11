use std::borrow::Cow;
use std::path::Path;

use wesl::Resolver;
use wesl::error::ResolveError;
use wesl::syntax::{ModulePath, PathOrigin};

const FULLSCREEN_VERTEX_OUTPUT: &str = "struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};";

const BEVY_MATHS: &str = "const PI: f32 = 3.141592653589793;
const HALF_PI: f32 = 1.57079632679;";
const BEVY_VIEW: &str = "struct View {
    clip_from_world: mat4x4<f32>,
    world_from_clip: mat4x4<f32>,
    world_from_view: mat4x4<f32>,
    world_position: vec3<f32>,
    view_from_clip: mat4x4<f32>,
};";

#[derive(Clone, Copy)]
pub struct ShaderPackage<'a> {
    pub name: &'a str,
    pub directory: &'a Path,
}

pub struct ShaderSources<'a> {
    pub packages: &'a [ShaderPackage<'a>],
    pub constants: String,
}

impl ShaderSources<'_> {
    fn directory(&self, path: &ModulePath) -> Option<&Path> {
        let found = match &path.origin {
            PathOrigin::Package(name) => self.packages.iter().find(|package| package.name == name),
            _ => self.packages.first(),
        };
        found.map(|package| package.directory)
    }
}

impl Resolver for ShaderSources<'_> {
    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        match &path.origin {
            PathOrigin::Package(package) if package.contains('/') => ModulePath {
                origin: PathOrigin::Package(
                    package.rsplit('/').next().unwrap_or(package).to_owned(),
                ),
                components: path.components.clone(),
            },
            _ => path.clone(),
        }
    }

    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, ResolveError> {
        let path = self.canonical_path(path);
        if let PathOrigin::Package(package) = &path.origin {
            match package.as_str() {
                "constants" => return Ok(Cow::Borrowed(&self.constants)),
                "bevy_core_pipeline" => return Ok(Cow::Borrowed(FULLSCREEN_VERTEX_OUTPUT)),
                "bevy_render" => match path.components.as_slice() {
                    [module] if module == "maths" => return Ok(Cow::Borrowed(BEVY_MATHS)),
                    [module] if module == "view" => return Ok(Cow::Borrowed(BEVY_VIEW)),
                    _ => {}
                },
                _ => {}
            }
        }
        let Some(directory) = self.directory(&path) else {
            return Err(ResolveError::ModuleNotFound(
                path.clone(),
                "no shader package of this name".to_owned(),
            ));
        };
        let file = directory
            .join(path.components.join("/"))
            .with_extension("wesl");
        std::fs::read_to_string(&file)
            .map(Cow::Owned)
            .map_err(|error| ResolveError::ModuleNotFound(path.clone(), error.to_string()))
    }
}

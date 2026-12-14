use mcrs_minecraft_render::sky::SkyEffects;

#[derive(Clone)]
pub struct DevKnobs {
    pub play_at_start: bool,
    pub raster_fraction: Option<f32>,
    pub draw_mask: Option<u32>,
    pub sky_draws_only: Option<SkyEffects>,
    #[cfg(target_os = "macos")]
    pub gputrace_path: Option<String>,
    #[cfg(not(target_family = "wasm"))]
    pub light_guard: Option<Guard>,
    #[cfg(not(target_family = "wasm"))]
    pub chunk_guard: Option<Guard>,
    #[cfg(not(target_family = "wasm"))]
    pub hot_clocks: bool,
    #[cfg(not(target_family = "wasm"))]
    pub monitor_primary: bool,
    pub census_interval: Option<std::time::Duration>,
    #[cfg(feature = "telemetry-tracy")]
    pub tracy_preview: bool,
    pub upload_budget: usize,
}

#[derive(Clone, Copy)]
pub struct Flight {
    pub speed: f32,
    pub turn_after: Option<f32>,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Guard {
    Warn,
    Panic,
}

use std::fmt::Write;
use std::mem;
use std::path::Path;

use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::{ShaderStages, TextureSampleType};
use mcrs_minecraft_mesh_format::DrawKind;
use naga::front::wgsl::parse_str;
use wesl::error::ResolveError;
use wesl::syntax::{ModulePath, PathOrigin};
use wesl::{CompileOptions, Resolver};

use crate::shader_layout::{
    ANIMATION_FRAME_STRUCT, BLOCK_OUTLINE_VIEW_BINDINGS, BindingCond, BindingDef, BindingKind,
    CAMERA_STRUCT, CULL_BINDINGS, CULL_ORDERED, CULL_QUAD, DEPTH_PYRAMID_BINDINGS, DRAW_ARG_ROWS,
    DRAW_ARGS_WGSL_FIELDS, GBUFFER_BINDINGS, HIZ_BINDINGS, HIZ_DOWN, HIZ_FROM_DEPTH,
    OUTLINE_FRAME_STRUCT, OUTLINE_STROKE_STRUCT, PARAMS_STRUCT, PRESENT_BINDINGS,
    RECONSTRUCTION_STRUCT, SECTION_DESC_STRUCT, SHOW_BINDINGS, SKY_STRUCT, SKY_TEXTURES_BINDINGS,
    SKY_VIEW_BINDINGS, SPRITE_ENTRY_STRUCT, Stages, TERRAIN_DRAW_BINDINGS, TERRAIN_VIEW_BINDINGS,
    TEXT_FRAME_STRUCT, TRANSPARENCY_BINDINGS, WORLD_TEXT_TEXTURES_BINDINGS,
    WORLD_TEXT_VIEW_BINDINGS,
};
use mcrs_minecraft_render_layout::{
    AnimationFrame, CameraUniform, DrawArgs, OutlineFrame, OutlineStroke, Params, Reconstruction,
    SectionDesc, SkyUniform, SpriteEntry, TextFrame,
};

fn generate_draw_arg_row(out: &mut String) {
    out.push_str("use mcrs_minecraft_mesh_format::DrawKind;\n");
    out.push_str("use wgpu::util::DrawIndirectArgs;\n\n");
    out.push_str("pub type DrawArgs = DrawIndirectArgs;\n\n");
    out.push_str("#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]\n");
    out.push_str("#[repr(u32)]\n");
    out.push_str("pub enum DrawArgRow {\n");
    for (index, (variant, _)) in DRAW_ARG_ROWS.iter().enumerate() {
        let _ = writeln!(out, "    {variant} = {index},");
    }
    out.push_str("}\n\nimpl DrawArgRow {\n");
    let _ = writeln!(out, "    pub const COUNT: usize = {};", DRAW_ARG_ROWS.len());
    out.push_str("    pub const TOTAL_SLOTS: usize = Self::COUNT * DrawKind::COUNT;\n");
    out.push_str("    pub(crate) const DRAW_ARGS_BYTES: u64 = size_of::<DrawArgs>() as u64;\n\n");
    out.push_str("    #[must_use]\n    pub const fn index(self) -> usize {\n        self as usize\n    }\n\n");
    out.push_str("    #[must_use]\n    pub const fn first_slot(self) -> usize {\n        self.index() * DrawKind::COUNT\n    }\n\n");
    out.push_str("    #[must_use]\n    pub const fn first_offset_bytes(self) -> u64 {\n        self.first_slot() as u64 * Self::DRAW_ARGS_BYTES\n    }\n\n");
    out.push_str("    #[must_use]\n    pub const fn slot(self, draw: DrawKind) -> usize {\n        self.first_slot() + draw.index()\n    }\n\n");
    out.push_str("    #[must_use]\n    pub const fn offset_bytes(self, draw: DrawKind) -> u64 {\n        self.first_offset_bytes() + draw.index() as u64 * Self::DRAW_ARGS_BYTES\n    }\n\n");
    out.push_str("    #[must_use]\n    pub const fn byte_len(rows: usize) -> u64 {\n        (rows * DrawKind::COUNT) as u64 * Self::DRAW_ARGS_BYTES\n    }\n");
    out.push_str("}\n\n");
}

fn generate_shared_types() -> String {
    let mut out = String::new();
    generate_draw_arg_row(&mut out);
    PARAMS_STRUCT.emit_rust(&mut out);
    CAMERA_STRUCT.emit_rust(&mut out);
    SECTION_DESC_STRUCT.emit_rust(&mut out);
    SPRITE_ENTRY_STRUCT.emit_rust(&mut out);
    ANIMATION_FRAME_STRUCT.emit_rust(&mut out);
    RECONSTRUCTION_STRUCT.emit_rust(&mut out);
    SKY_STRUCT.emit_rust(&mut out);
    TEXT_FRAME_STRUCT.emit_rust(&mut out);
    OUTLINE_FRAME_STRUCT.emit_rust(&mut out);
    OUTLINE_STROKE_STRUCT.emit_rust(&mut out);
    if out.ends_with("\n\n") {
        out.pop();
    }
    out
}

fn emit_binding_consts(out: &mut String, bindings: &[BindingDef]) {
    for binding in bindings {
        let _ = writeln!(
            out,
            "    pub const {}: u32 = {};",
            binding.const_name, binding.slot
        );
    }
    out.push('\n');
}

#[derive(Clone, Copy)]
enum SlotPath {
    Associated,
    Imported,
}

impl SlotPath {
    fn of(self, binding: &BindingDef) -> String {
        match self {
            Self::Associated => format!("Self::{}", binding.const_name),
            Self::Imported => binding.const_name.to_owned(),
        }
    }
}

fn push_entry_build(out: &mut String, indent: &str, binding: &BindingDef) {
    let call = binding.kind.layout_call();
    let stages = binding.stages.rust_expr();
    let slot = SlotPath::Associated.of(binding);
    let one_line = format!("{indent}{call}.build({slot}, {stages}),");
    if one_line.len() <= 100 {
        out.push_str(&one_line);
        out.push('\n');
    } else if matches!(binding.stages, Stages::All) {
        let _ = writeln!(
            out,
            "{indent}{call}.build(\n{indent}    {slot},\n{indent}    {stages},\n{indent}),"
        );
    } else {
        let _ = writeln!(out, "{indent}{call}\n{indent}    .build({slot}, {stages}),");
    }
}

fn emit_subset_layout(out: &mut String, label: &str, subset: &[BindingDef]) {
    out.push_str("    pub fn layout() -> BindGroupLayoutDescriptor {\n");
    out.push_str("        BindGroupLayoutDescriptor::new(\n");
    let _ = writeln!(out, "            \"{label}\",");
    if let [only] = subset {
        let call = only.kind.layout_call();
        let stages = only.stages.rust_expr();
        let slot = SlotPath::Associated.of(only);
        let one_line = format!("            &[{call}.build({slot}, {stages})],");
        if one_line.len() <= 100 {
            out.push_str(&one_line);
            out.push('\n');
        } else if call.len() <= 60 {
            let _ = writeln!(
                out,
                "            &[{call}\n                .build({slot}, {stages})],"
            );
        } else {
            out.push_str("            &[\n");
            push_entry_build(out, "                ", only);
            out.push_str("            ],\n");
        }
    } else {
        out.push_str("            &[\n");
        for binding in subset {
            push_entry_build(out, "                ", binding);
        }
        out.push_str("            ],\n");
    }
    out.push_str("        )\n    }\n\n");
}

fn emit_subset_entries(out: &mut String, subset: &[BindingDef], slots: SlotPath) {
    let count = subset.len();
    let _ = writeln!(
        out,
        "    pub fn entries(self) -> [BindGroupEntry<'a>; {count}] {{"
    );
    out.push_str(if count == 1 {
        "        ["
    } else {
        "        [\n"
    });
    for (idx, binding) in subset.iter().enumerate() {
        let resource = binding.kind.resource_expr(binding.name);
        let slot = slots.of(binding);
        if count == 1 && idx == 0 {
            let _ = writeln!(
                out,
                "BindGroupEntry {{\n            binding: {slot},\n            resource: {resource},\n        }}]"
            );
        } else {
            let _ = writeln!(
                out,
                "            BindGroupEntry {{\n                binding: {slot},\n                resource: {resource},\n            }},"
            );
        }
    }
    if count != 1 {
        out.push_str("        ]\n");
    }
    out.push_str("    }\n");
}

fn emit_entries_struct(out: &mut String, visibility: &str, subset: &[BindingDef], name: &str) {
    let _ = writeln!(out, "{visibility} struct {name}<'a> {{");
    for binding in subset {
        let _ = writeln!(
            out,
            "    pub {}: {},",
            binding.name,
            binding.kind.entry_param_ty()
        );
    }
    out.push_str("}\n\n");
}

fn emit_group(
    out: &mut String,
    visibility: &str,
    name: &str,
    label: &str,
    bindings: &[BindingDef],
    variant_mask: Option<u8>,
) {
    let subset: Vec<BindingDef> = bindings
        .iter()
        .copied()
        .filter(|binding| variant_mask.is_none_or(|mask| binding.variants & mask != 0))
        .collect();
    emit_entries_struct(out, visibility, &subset, name);
    let _ = writeln!(out, "impl<'a> {name}<'a> {{");
    emit_binding_consts(out, &subset);
    emit_subset_layout(out, label, &subset);
    emit_subset_entries(out, &subset, SlotPath::Associated);
    out.push_str("}\n\n");
}

fn collect_identifiers(body: &str) -> std::collections::BTreeSet<String> {
    let mut tokens = std::collections::BTreeSet::new();
    let mut in_string = false;
    let mut escaped = false;
    let mut word = String::new();
    for ch in body.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            if !word.is_empty() {
                tokens.insert(std::mem::take(&mut word));
            }
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else if !word.is_empty() {
            tokens.insert(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        tokens.insert(word);
    }
    tokens
}

fn used_super_symbols(body: &str) -> Vec<&'static str> {
    let tokens = collect_identifiers(body);
    let mut used = Vec::new();
    for source in IMPORT_GROUPS.iter().copied().flatten() {
        for sym in source.symbols.iter().copied() {
            if tokens.contains(sym) || (sym == "ShaderType" && tokens.contains("ViewUniform")) {
                used.push(sym);
            }
        }
    }
    used.sort_unstable();
    used
}

fn emit_terrain_draw_layout(out: &mut String) {
    out.push_str("    pub fn layout(path: RenderPath) -> BindGroupLayoutDescriptor {\n");
    out.push_str("        let words_layout = Words::layout(path);\n");
    out.push_str("        let mut entries = vec![\n");
    for binding in TERRAIN_DRAW_BINDINGS {
        if binding.cond == BindingCond::Always {
            push_entry_build(out, "            ", binding);
        }
    }
    out.push_str("        ];\n        if path.is_full() {\n");
    for binding in TERRAIN_DRAW_BINDINGS {
        if binding.cond == BindingCond::FullOnly {
            let call = binding.kind.layout_call();
            let slot = SlotPath::Associated.of(binding);
            let stages = binding.stages.rust_expr();
            let line = format!("            entries.push({call}.build({slot}, {stages}));");
            if line.len() <= 100 {
                out.push_str(&line);
                out.push('\n');
            } else {
                out.push_str("            entries.push(\n");
                push_entry_build(out, "                ", binding);
                out.push_str("            );\n");
            }
        }
    }
    out.push_str("        }\n        BindGroupLayoutDescriptor::new(\"terrain draw data\", &entries)\n    }\n\n");
}

fn emit_terrain_draw_entries(out: &mut String) {
    out.push_str("    pub fn entries(self) -> Vec<BindGroupEntry<'a>> {\n");
    out.push_str("        let mut out = vec![\n");
    for binding in TERRAIN_DRAW_BINDINGS {
        if binding.cond == BindingCond::Always {
            let resource = binding.kind.resource_expr(binding.name);
            let slot = SlotPath::Associated.of(binding);
            let _ = writeln!(
                out,
                "            BindGroupEntry {{\n                binding: {slot},\n                resource: {resource},\n            }},"
            );
        }
    }
    out.push_str("        ];\n");
    for binding in TERRAIN_DRAW_BINDINGS {
        if binding.cond == BindingCond::FullOnly {
            let slot = SlotPath::Associated.of(binding);
            let _ = writeln!(out, "        if let Some(buf) = self.{} {{", binding.name);
            let _ = writeln!(
                out,
                "            out.push(BindGroupEntry {{\n                binding: {slot},\n                resource: buf.as_entire_binding(),\n            }});"
            );
            out.push_str("        }\n");
        }
    }
    out.push_str("        out\n    }\n");
}

fn emit_terrain_draw_group(out: &mut String) {
    out.push_str("pub struct TerrainDrawEntries<'a> {\n");
    for binding in TERRAIN_DRAW_BINDINGS {
        let param_ty = binding.kind.entry_param_ty();
        if binding.cond == BindingCond::FullOnly {
            let _ = writeln!(out, "    pub {}: Option<{param_ty}>,", binding.name);
        } else {
            let _ = writeln!(out, "    pub {}: {param_ty},", binding.name);
        }
    }
    out.push_str("}\n\n");
    out.push_str("impl<'a> TerrainDrawEntries<'a> {\n");
    emit_binding_consts(out, TERRAIN_DRAW_BINDINGS);
    emit_terrain_draw_layout(out);
    emit_terrain_draw_entries(out);
    out.push_str("}\n\n");
}

struct ImportSource {
    path: &'static str,
    symbols: &'static [&'static str],
}

const IMPORT_GROUPS: &[&[ImportSource]] = &[
    &[ImportSource {
        path: "std::num",
        symbols: &["NonZeroU64"],
    }],
    &[
        ImportSource {
            path: "bevy::render::render_resource::binding_types",
            symbols: &[
                "sampler",
                "storage_buffer_read_only_sized",
                "storage_buffer_sized",
                "texture_2d",
                "texture_2d_array",
                "texture_depth_2d",
                "texture_storage_2d",
                "uniform_buffer_sized",
            ],
        },
        ImportSource {
            path: "bevy::render::render_resource",
            symbols: &[
                "BindGroupEntry",
                "BindGroupLayoutDescriptor",
                "BindingResource",
                "Buffer",
                "BufferBinding",
                "Sampler",
                "SamplerBindingType",
                "ShaderStages",
                "ShaderType",
                "StorageTextureAccess",
                "TextureFormat",
                "TextureSampleType",
                "TextureView",
            ],
        },
        ImportSource {
            path: "bevy::render::view",
            symbols: &["ViewUniform"],
        },
    ],
    &[
        ImportSource {
            path: "mcrs_minecraft_render_format::depth_pyramid",
            symbols: &["ENTRY", "PYRAMID"],
        },
        ImportSource {
            path: "mcrs_minecraft_render_frame",
            symbols: &["RenderPath"],
        },
        ImportSource {
            path: "mcrs_minecraft_render_layout",
            symbols: &[
                "CAMERA_SIZE",
                "OUTLINE_FRAME_SIZE",
                "OUTLINE_STROKE_SIZE",
                "PARAMS_SIZE",
                "RECONSTRUCTION_SIZE",
                "SKY_SIZE",
                "TEXT_FRAME_SIZE",
            ],
        },
    ],
    &[ImportSource {
        path: "mcrs_minecraft_render_sprites",
        symbols: &["Words"],
    }],
];

fn emit_use(out: &mut String, path: &str, symbols: &[&str]) {
    if let [only] = symbols {
        let _ = writeln!(out, "use {path}::{only};");
        return;
    }
    let single = format!("use {path}::{{{}}};", symbols.join(", "));
    if single.len() <= 100 {
        out.push_str(&single);
        out.push('\n');
        return;
    }
    let _ = writeln!(out, "use {path}::{{");
    let mut line = String::from("   ");
    for (index, sym) in symbols.iter().enumerate() {
        let max_width = if index + 1 == symbols.len() { 100 } else { 99 };
        if line.len() + 1 + sym.len() + 1 > max_width {
            out.push_str(&line);
            out.push('\n');
            line.clear();
            line.push_str("   ");
        }
        line.push(' ');
        line.push_str(sym);
        line.push(',');
    }
    out.push_str(&line);
    out.push_str("\n};\n");
}

fn emit_bindings_header(out: &mut String, body: &str) {
    let used = used_super_symbols(body);
    for group in IMPORT_GROUPS {
        let mut wrote = false;
        for source in *group {
            let symbols: Vec<&str> = source
                .symbols
                .iter()
                .copied()
                .filter(|sym| used.contains(sym))
                .collect();
            if !symbols.is_empty() {
                emit_use(out, source.path, &symbols);
                wrote = true;
            }
        }
        if wrote {
            out.push('\n');
        }
    }
}

fn emit_cull_bindings(out: &mut String) {
    emit_group(
        out,
        "pub",
        "CullOrderedEntries",
        "terrain cull data",
        CULL_BINDINGS,
        Some(CULL_ORDERED),
    );
    emit_group(
        out,
        "pub",
        "CullQuadEntries",
        "terrain quad cull data",
        CULL_BINDINGS,
        Some(CULL_QUAD),
    );
}

fn emit_hiz_bindings(out: &mut String) {
    emit_group(
        out,
        "pub",
        "HizFromDepthEntries",
        "hiz from depth",
        HIZ_BINDINGS,
        Some(HIZ_FROM_DEPTH),
    );
    emit_group(
        out,
        "pub",
        "HizDownEntries",
        "hiz down",
        HIZ_BINDINGS,
        Some(HIZ_DOWN),
    );
}

fn emit_terrain_bindings(out: &mut String) {
    emit_group(
        out,
        "pub",
        "TerrainViewEntries",
        "terrain frame",
        TERRAIN_VIEW_BINDINGS,
        None,
    );
    emit_terrain_draw_group(out);
}

fn emit_gbuffer_bindings(out: &mut String) {
    emit_group(
        out,
        "pub(crate)",
        "GbufferEntries",
        "deferred gbuffer",
        GBUFFER_BINDINGS,
        None,
    );
    emit_group(
        out,
        "pub",
        "PresentEntries",
        "present",
        PRESENT_BINDINGS,
        None,
    );
}

fn emit_transparency_bindings(out: &mut String) {
    emit_group(
        out,
        "pub(crate)",
        "TransparencyEntries",
        "improved transparency",
        TRANSPARENCY_BINDINGS,
        None,
    );
    let combined: Vec<BindingDef> = GBUFFER_BINDINGS
        .iter()
        .chain(TRANSPARENCY_BINDINGS.iter())
        .copied()
        .collect();
    emit_group(
        out,
        "pub(crate)",
        "TransparentGbufferEntries",
        "deferred gbuffer with improved transparency",
        &combined,
        None,
    );
}

fn emit_depth_pyramid_bindings(out: &mut String) {
    emit_entries_struct(out, "pub", DEPTH_PYRAMID_BINDINGS, "DepthPyramidEntries");
    out.push_str("impl<'a> DepthPyramidEntries<'a> {\n");
    out.push_str("    pub fn layout() -> BindGroupLayoutDescriptor {\n");
    out.push_str("        BindGroupLayoutDescriptor::new(\"depth pyramid\", &[ENTRY])\n");
    out.push_str("    }\n\n");
    emit_subset_entries(out, DEPTH_PYRAMID_BINDINGS, SlotPath::Imported);
    out.push_str("}\n\n");
}

fn emit_hiz_owned_bindings(out: &mut String) {
    emit_hiz_bindings(out);
    emit_depth_pyramid_bindings(out);
}

fn emit_show_bindings(out: &mut String) {
    emit_group(
        out,
        "pub(crate)",
        "ShowEntries",
        "show depth",
        SHOW_BINDINGS,
        None,
    );
}

fn emit_sky_bindings(out: &mut String) {
    emit_group(
        out,
        "pub(crate)",
        "SkyViewEntries",
        "sky view",
        SKY_VIEW_BINDINGS,
        None,
    );
    emit_group(
        out,
        "pub(crate)",
        "SkyTexturesEntries",
        "sky textures",
        SKY_TEXTURES_BINDINGS,
        None,
    );
}

fn emit_world_text_bindings(out: &mut String) {
    emit_group(
        out,
        "pub",
        "WorldTextViewEntries",
        "world text view",
        WORLD_TEXT_VIEW_BINDINGS,
        None,
    );
    emit_group(
        out,
        "pub",
        "WorldTextTexturesEntries",
        "world text texture",
        WORLD_TEXT_TEXTURES_BINDINGS,
        None,
    );
}

fn emit_block_outline_bindings(out: &mut String) {
    emit_group(
        out,
        "pub",
        "BlockOutlineViewEntries",
        "block outline view",
        BLOCK_OUTLINE_VIEW_BINDINGS,
        None,
    );
}

struct BindingOwner {
    path: &'static str,
    emit: fn(&mut String),
}

const BINDING_OWNERS: &[BindingOwner] = &[
    BindingOwner {
        path: "../mcrs_minecraft_render_terrain/src/terrain_bindings.rs",
        emit: emit_terrain_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render_terrain/src/cull_bindings.rs",
        emit: emit_cull_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render_deferred/src/gbuffer_bindings.rs",
        emit: emit_gbuffer_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render_deferred/src/transparency_bindings.rs",
        emit: emit_transparency_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render_deferred/src/hiz_bindings.rs",
        emit: emit_hiz_owned_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render/src/show_bindings.rs",
        emit: emit_show_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render/src/sky_bindings.rs",
        emit: emit_sky_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render/src/world_text_bindings.rs",
        emit: emit_world_text_bindings,
    },
    BindingOwner {
        path: "../mcrs_minecraft_render/src/block_outline_bindings.rs",
        emit: emit_block_outline_bindings,
    },
];

fn generate_owner_bindings(owner: &BindingOwner) -> String {
    let mut body = String::new();
    (owner.emit)(&mut body);
    if body.ends_with("\n\n") {
        body.pop();
    }
    let mut out = String::new();
    emit_bindings_header(&mut out, &body);
    out.push_str(&body);
    out
}

fn emit_wgsl_bindings(out: &mut String, group: u32, bindings: &[BindingDef]) {
    for binding in bindings {
        out.push_str(
            &binding
                .kind
                .wgsl_decl(group, binding.slot, binding.name, binding.cond),
        );
    }
}

fn wgsl_module_with_bindings(imports: &[&str], group: u32, bindings: &[BindingDef]) -> String {
    let mut out = String::new();
    for import in imports {
        let _ = writeln!(out, "import {import};");
    }
    if !imports.is_empty() {
        out.push('\n');
    }
    emit_wgsl_bindings(&mut out, group, bindings);
    out
}

fn generate_cull_wesl() -> String {
    let mut out = String::new();
    out.push_str("import mcrs_minecraft_render_layout::shaders::include::fields::Group;\n");
    out.push_str(
        "import mcrs_minecraft_render_layout::shaders::include::section_layout::SectionDesc;\n\n",
    );
    out.push_str("struct DrawArgs {\n");
    for field in DRAW_ARGS_WGSL_FIELDS {
        let _ = writeln!(out, "    {}: {},", field.name, field.ty.wgsl_ty());
    }
    out.push_str("}\n\n");
    let _ = writeln!(out, "const DRAW_KINDS: u32 = {}u;", DrawKind::COUNT);
    for (index, (_, wgsl_const)) in DRAW_ARG_ROWS.iter().enumerate() {
        let _ = writeln!(out, "const {wgsl_const}: u32 = {index}u;");
    }
    out.push('\n');
    emit_wgsl_bindings(&mut out, 1, CULL_BINDINGS);
    out.push('\n');
    emit_wgsl_bindings(&mut out, 2, DEPTH_PYRAMID_BINDINGS);
    out
}

fn generate_wesl_files() -> Vec<(&'static str, String)> {
    let mut frame = String::new();
    PARAMS_STRUCT.emit_wgsl(&mut frame);
    CAMERA_STRUCT.emit_wgsl(&mut frame);
    emit_wgsl_bindings(&mut frame, 0, TERRAIN_VIEW_BINDINGS);

    let mut section_layout = String::new();
    SECTION_DESC_STRUCT.emit_wgsl(&mut section_layout);

    let mut sprites_layout = String::new();
    SPRITE_ENTRY_STRUCT.emit_wgsl(&mut sprites_layout);
    ANIMATION_FRAME_STRUCT.emit_wgsl(&mut sprites_layout);
    let _ = writeln!(sprites_layout, "const STILL: u32 = 0xFFFFFFFFu;");

    let terrain_layout = wgsl_module_with_bindings(&[], 1, TERRAIN_DRAW_BINDINGS);
    let cull_layout = generate_cull_wesl();
    let mut reconstruct = String::new();
    RECONSTRUCTION_STRUCT.emit_wgsl(&mut reconstruct);

    let reconstruct_import =
        "mcrs_minecraft_render_layout::shaders::include::reconstruct::Reconstruction";
    let gbuffer_layout = wgsl_module_with_bindings(&[reconstruct_import], 2, GBUFFER_BINDINGS);
    let gbuffer_views_layout =
        wgsl_module_with_bindings(&[reconstruct_import], 1, GBUFFER_BINDINGS);
    let transparency_layout = wgsl_module_with_bindings(&[], 2, TRANSPARENCY_BINDINGS);

    let mut sky = String::new();
    SKY_STRUCT.emit_wgsl(&mut sky);

    let mut sky_layout = wgsl_module_with_bindings(
        &[
            "bevy_render::view::View",
            "mcrs_minecraft_render_layout::shaders::include::sky::Sky",
        ],
        0,
        SKY_VIEW_BINDINGS,
    );
    sky_layout.push('\n');
    emit_wgsl_bindings(&mut sky_layout, 1, SKY_TEXTURES_BINDINGS);

    let mut world_text_layout = String::new();
    TEXT_FRAME_STRUCT.emit_wgsl(&mut world_text_layout);
    emit_wgsl_bindings(&mut world_text_layout, 0, WORLD_TEXT_VIEW_BINDINGS);
    world_text_layout.push('\n');
    emit_wgsl_bindings(&mut world_text_layout, 1, WORLD_TEXT_TEXTURES_BINDINGS);

    let mut block_outline_layout = String::new();
    OUTLINE_FRAME_STRUCT.emit_wgsl(&mut block_outline_layout);
    OUTLINE_STROKE_STRUCT.emit_wgsl(&mut block_outline_layout);
    emit_wgsl_bindings(&mut block_outline_layout, 0, BLOCK_OUTLINE_VIEW_BINDINGS);

    vec![
        ("src/shaders/include/frame.wesl", frame),
        ("src/shaders/include/section_layout.wesl", section_layout),
        ("src/shaders/include/sprites_layout.wesl", sprites_layout),
        ("src/shaders/include/terrain_layout.wesl", terrain_layout),
        ("src/shaders/include/cull_layout.wesl", cull_layout),
        ("src/shaders/include/reconstruct.wesl", reconstruct),
        ("src/shaders/include/gbuffer_layout.wesl", gbuffer_layout),
        (
            "src/shaders/include/gbuffer_views_layout.wesl",
            gbuffer_views_layout,
        ),
        (
            "src/shaders/include/transparency_layout.wesl",
            transparency_layout,
        ),
        ("src/shaders/include/sky.wesl", sky),
        ("src/shaders/include/sky_layout.wesl", sky_layout),
        (
            "src/shaders/include/hiz_layout.wesl",
            wgsl_module_with_bindings(&[], 0, HIZ_BINDINGS),
        ),
        (
            "src/shaders/include/present_layout.wesl",
            wgsl_module_with_bindings(&[], 0, PRESENT_BINDINGS),
        ),
        (
            "src/shaders/include/show_layout.wesl",
            wgsl_module_with_bindings(&[], 0, SHOW_BINDINGS),
        ),
        (
            "src/shaders/include/world_text_layout.wesl",
            world_text_layout,
        ),
        (
            "src/shaders/include/block_outline_layout.wesl",
            block_outline_layout,
        ),
    ]
}

#[expect(
    clippy::disallowed_methods,
    reason = "MCRS_BLESS rewrites generated layout files only when requested by the developer"
)]
fn bless_or_check(path: &Path, generated: &str) {
    if std::env::var("MCRS_BLESS").is_ok_and(|value| value == "1") {
        std::fs::write(path, generated).expect("cannot rewrite generated layout file");
        return;
    }
    let checked_in = std::fs::read_to_string(path).unwrap_or_default();
    assert_eq!(
        checked_in,
        generated,
        "{} is stale; rerun `MCRS_BLESS=1 cargo nextest run -p mcrs_minecraft_render_layout`",
        path.display()
    );
}

#[test]
fn the_generated_shared_types_bindings_and_wesl_match_the_layout_tables() {
    let root = std::path::Path::new(".");
    bless_or_check(&root.join("src/shared_types.rs"), &generate_shared_types());
    for owner in BINDING_OWNERS {
        bless_or_check(&root.join(owner.path), &generate_owner_bindings(owner));
    }
    for (rel, content) in generate_wesl_files() {
        bless_or_check(&root.join(rel), &content);
    }
}

#[test]
fn the_depth_pyramid_entry_of_the_format_matches_its_binding_row() {
    let [
        BindingDef {
            slot,
            stages: Stages::ComputeFragment,
            kind: BindingKind::Texture2D { filterable },
            ..
        },
    ] = DEPTH_PYRAMID_BINDINGS
    else {
        panic!("the depth pyramid row is one fragment and compute 2d texture");
    };
    assert_eq!(
        mcrs_minecraft_render_format::depth_pyramid::ENTRY,
        texture_2d(TextureSampleType::Float {
            filterable: *filterable
        })
        .build(*slot, ShaderStages::COMPUTE | ShaderStages::FRAGMENT)
    );
}

struct NagaCheck {
    struct_name: &'static str,
    rust_size: usize,
    uniform: bool,
    min_stride_bytes: usize,
    fields: &'static [(&'static str, usize)],
}

fn verify_naga_struct(wgsl_source: &str, check: &NagaCheck) {
    let module = parse_str(wgsl_source).expect("generated WGSL parses with naga");
    let Some(naga::TypeInner::Struct { members, span }) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some(check.struct_name))
        .map(|(_, ty)| &ty.inner)
    else {
        panic!("missing WGSL struct {}", check.struct_name);
    };
    let shader_fields: Vec<(&str, usize)> = members
        .iter()
        .map(|member| (member.name.as_deref().unwrap_or(""), member.offset as usize))
        .collect();
    assert_eq!(
        shader_fields.as_slice(),
        check.fields,
        "field offsets mismatch for WGSL struct {}",
        check.struct_name
    );
    let expected_size = if check.uniform {
        (*span as usize)
            .max(check.min_stride_bytes)
            .next_multiple_of(16)
    } else {
        (*span as usize).max(check.min_stride_bytes)
    };
    assert_eq!(
        check.rust_size, expected_size,
        "size mismatch for {}",
        check.struct_name
    );
}

#[test]
fn terrain_frame_structs_match_naga_offsets_and_sizes() {
    verify_naga_struct(
        include_str!("../../src/shaders/include/frame.wesl"),
        &NagaCheck {
            struct_name: "Params",
            rust_size: mem::size_of::<Params>(),
            uniform: true,
            min_stride_bytes: 0,
            fields: &[
                ("group_base", mem::offset_of!(Params, group_base)),
                ("group_count", mem::offset_of!(Params, group_count)),
                ("visible_base", mem::offset_of!(Params, visible_base)),
                ("args_index", mem::offset_of!(Params, args_index)),
                ("counter", mem::offset_of!(Params, counter)),
                ("flags", mem::offset_of!(Params, flags)),
            ],
        },
    );
    verify_naga_struct(
        include_str!("../../src/shaders/include/frame.wesl"),
        &NagaCheck {
            struct_name: "Camera",
            rust_size: mem::size_of::<CameraUniform>(),
            uniform: true,
            min_stride_bytes: 0,
            fields: &[
                (
                    "clip_from_relative",
                    mem::offset_of!(CameraUniform, clip_from_relative),
                ),
                ("frustum", mem::offset_of!(CameraUniform, frustum)),
                ("section", mem::offset_of!(CameraUniform, section)),
                ("offset", mem::offset_of!(CameraUniform, offset)),
                ("hiz_levels", mem::offset_of!(CameraUniform, hiz_levels)),
                ("quad_cull", mem::offset_of!(CameraUniform, quad_cull)),
                ("viewport", mem::offset_of!(CameraUniform, viewport)),
                ("shade_table", mem::offset_of!(CameraUniform, shade_table)),
                (
                    "render_distance",
                    mem::offset_of!(CameraUniform, render_distance),
                ),
                (
                    "raster_viewport",
                    mem::offset_of!(CameraUniform, raster_viewport),
                ),
                ("fog_color", mem::offset_of!(CameraUniform, fog_color)),
                (
                    "fog_environmental",
                    mem::offset_of!(CameraUniform, fog_environmental),
                ),
                (
                    "fog_render_distance",
                    mem::offset_of!(CameraUniform, fog_render_distance),
                ),
            ],
        },
    );
    verify_naga_struct(
        include_str!("../../src/shaders/include/section_layout.wesl"),
        &NagaCheck {
            struct_name: "SectionDesc",
            rust_size: mem::size_of::<SectionDesc>(),
            uniform: false,
            min_stride_bytes: 0,
            fields: &[
                ("x", mem::offset_of!(SectionDesc, section)),
                ("y", mem::offset_of!(SectionDesc, section) + 4),
                ("z", mem::offset_of!(SectionDesc, section) + 8),
                ("scale", mem::offset_of!(SectionDesc, scale)),
                ("face_base", mem::offset_of!(SectionDesc, face_base)),
            ],
        },
    );
    assert_eq!(
        SECTION_DESC_STRUCT.padded_size(),
        mem::size_of::<SectionDesc>()
    );
}

#[test]
fn terrain_material_and_cull_structs_match_naga_offsets_and_sizes() {
    let sprites_wgsl = include_str!("../../src/shaders/include/sprites_layout.wesl");
    verify_naga_struct(
        sprites_wgsl,
        &NagaCheck {
            struct_name: "SpriteEntry",
            rust_size: mem::size_of::<SpriteEntry>(),
            uniform: false,
            min_stride_bytes: 0,
            fields: &[
                ("array_layer", mem::offset_of!(SpriteEntry, array_layer)),
                ("animation", mem::offset_of!(SpriteEntry, animation)),
            ],
        },
    );
    assert_eq!(
        SPRITE_ENTRY_STRUCT.padded_size(),
        mem::size_of::<SpriteEntry>()
    );
    verify_naga_struct(
        sprites_wgsl,
        &NagaCheck {
            struct_name: "AnimationFrame",
            rust_size: mem::size_of::<AnimationFrame>(),
            uniform: false,
            min_stride_bytes: ANIMATION_FRAME_STRUCT.padded_size(),
            fields: &[
                ("layer", mem::offset_of!(AnimationFrame, layer)),
                ("next", mem::offset_of!(AnimationFrame, next)),
                ("blend", mem::offset_of!(AnimationFrame, blend)),
            ],
        },
    );
    let cull_wgsl = wesl_resolve_file("shaders/include/cull_layout.wesl");
    verify_naga_struct(
        &cull_wgsl,
        &NagaCheck {
            struct_name: "DrawArgs",
            rust_size: mem::size_of::<DrawArgs>(),
            uniform: false,
            min_stride_bytes: 0,
            fields: &[
                ("vertex_count", mem::offset_of!(DrawArgs, vertex_count)),
                ("instance_count", mem::offset_of!(DrawArgs, instance_count)),
                ("first_vertex", mem::offset_of!(DrawArgs, first_vertex)),
                ("first_instance", mem::offset_of!(DrawArgs, first_instance)),
            ],
        },
    );
    verify_naga_struct(
        include_str!("../../src/shaders/include/fields.wesl"),
        &NagaCheck {
            struct_name: "Group",
            rust_size: mem::size_of::<mcrs_minecraft_mesh_format::Group>(),
            uniform: false,
            min_stride_bytes: 0,
            fields: &[
                (
                    "quad_base",
                    mem::offset_of!(mcrs_minecraft_mesh_format::Group, quad_base),
                ),
                (
                    "quad_count",
                    mem::offset_of!(mcrs_minecraft_mesh_format::Group, quad_count),
                ),
                (
                    "section",
                    mem::offset_of!(mcrs_minecraft_mesh_format::Group, section),
                ),
                (
                    "face",
                    mem::offset_of!(mcrs_minecraft_mesh_format::Group, face),
                ),
                (
                    "bounds",
                    mem::offset_of!(mcrs_minecraft_mesh_format::Group, bounds),
                ),
            ],
        },
    );
}

const OUTLINE_CHECKS: &[NagaCheck] = &[
    NagaCheck {
        struct_name: "OutlineFrame",
        rust_size: mem::size_of::<OutlineFrame>(),
        uniform: true,
        min_stride_bytes: 0,
        fields: &[
            (
                "view_from_relative",
                mem::offset_of!(OutlineFrame, view_from_relative),
            ),
            (
                "clip_from_view",
                mem::offset_of!(OutlineFrame, clip_from_view),
            ),
            ("fog_color", mem::offset_of!(OutlineFrame, fog_color)),
            ("viewport", mem::offset_of!(OutlineFrame, viewport)),
            (
                "fog_environmental",
                mem::offset_of!(OutlineFrame, fog_environmental),
            ),
            (
                "fog_render_distance",
                mem::offset_of!(OutlineFrame, fog_render_distance),
            ),
            (
                "camera_offset",
                mem::offset_of!(OutlineFrame, camera_offset),
            ),
            ("view_scale", mem::offset_of!(OutlineFrame, view_scale)),
            ("section", mem::offset_of!(OutlineFrame, section)),
            (
                "view_z_offset",
                mem::offset_of!(OutlineFrame, view_z_offset),
            ),
        ],
    },
    NagaCheck {
        struct_name: "OutlineStroke",
        rust_size: mem::size_of::<OutlineStroke>(),
        uniform: true,
        min_stride_bytes: 0,
        fields: &[
            ("color", mem::offset_of!(OutlineStroke, color)),
            ("block", mem::offset_of!(OutlineStroke, block)),
            ("min_width", mem::offset_of!(OutlineStroke, min_width)),
            (
                "width_per_viewport_pixel",
                mem::offset_of!(OutlineStroke, width_per_viewport_pixel),
            ),
        ],
    },
];

#[test]
fn pass_and_view_structs_match_naga_offsets_and_sizes() {
    verify_naga_struct(
        include_str!("../../src/shaders/include/reconstruct.wesl"),
        &NagaCheck {
            struct_name: "Reconstruction",
            rust_size: mem::size_of::<Reconstruction>(),
            uniform: true,
            min_stride_bytes: 0,
            fields: &[
                (
                    "relative_from_clip",
                    mem::offset_of!(Reconstruction, relative_from_clip),
                ),
                ("viewport", mem::offset_of!(Reconstruction, viewport)),
            ],
        },
    );
    verify_naga_struct(
        include_str!("../../src/shaders/include/sky.wesl"),
        &NagaCheck {
            struct_name: "Sky",
            rust_size: mem::size_of::<SkyUniform>(),
            uniform: true,
            min_stride_bytes: 0,
            fields: &[
                ("disc", mem::offset_of!(SkyUniform, disc)),
                ("sunrise", mem::offset_of!(SkyUniform, sunrise)),
                ("angles", mem::offset_of!(SkyUniform, angles)),
                ("moon", mem::offset_of!(SkyUniform, moon)),
                ("fog", mem::offset_of!(SkyUniform, fog)),
                ("cloud_color", mem::offset_of!(SkyUniform, cloud_color)),
                ("cloud", mem::offset_of!(SkyUniform, cloud)),
                ("sky_light", mem::offset_of!(SkyUniform, sky_light)),
                ("block_light", mem::offset_of!(SkyUniform, block_light)),
                ("ambient", mem::offset_of!(SkyUniform, ambient)),
                ("occluder", mem::offset_of!(SkyUniform, occluder)),
            ],
        },
    );
    verify_naga_struct(
        include_str!("../../src/shaders/include/world_text_layout.wesl"),
        &NagaCheck {
            struct_name: "TextFrame",
            rust_size: mem::size_of::<TextFrame>(),
            uniform: true,
            min_stride_bytes: 0,
            fields: &[
                (
                    "clip_from_relative",
                    mem::offset_of!(TextFrame, clip_from_relative),
                ),
                ("section", mem::offset_of!(TextFrame, section)),
            ],
        },
    );
    let outline = include_str!("../../src/shaders/include/block_outline_layout.wesl");
    for check in OUTLINE_CHECKS {
        verify_naga_struct(outline, check);
    }
}

fn wesl_resolve_file(rel: &str) -> String {
    struct LocalResolver;
    impl Resolver for LocalResolver {
        fn resolve_source<'a>(
            &'a self,
            path: &ModulePath,
        ) -> Result<std::borrow::Cow<'a, str>, ResolveError> {
            let file_path = match &path.origin {
                PathOrigin::Package(pkg) if pkg == "mcrs_minecraft_render_layout" => {
                    let tail: String = path.components.join("/");
                    std::path::Path::new(".").join(format!("src/{tail}.wesl"))
                }
                _ => {
                    return Err(ResolveError::ModuleNotFound(
                        path.clone(),
                        "unexpected package in layout check".to_owned(),
                    ));
                }
            };
            let src = std::fs::read_to_string(&file_path)
                .map_err(|err| ResolveError::ModuleNotFound(path.clone(), err.to_string()))?;
            Ok(std::borrow::Cow::Owned(src))
        }
    }
    let root = ModulePath {
        origin: PathOrigin::Package("mcrs_minecraft_render_layout".to_owned()),
        components: rel
            .trim_end_matches(".wesl")
            .split('/')
            .map(ToOwned::to_owned)
            .collect(),
    };
    let options = CompileOptions {
        imports: true,
        condcomp: true,
        strip: false,
        visibility: false,
        ..CompileOptions::default()
    };
    let compiled = wesl::compile(&root, &options, &LocalResolver).expect("generated WESL compiles");
    compiled.to_string()
}

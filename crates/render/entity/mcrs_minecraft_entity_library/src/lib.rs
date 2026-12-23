mod capacities;
mod climate;
mod cpu_inputs;
mod entity_diagnostic;
mod entity_library;
mod entity_pack;
mod frame_queries;
mod impostor_frame;
mod pose_program;
mod records;
mod skin_image;
mod slot_records;
mod variant_source;
mod variants;

pub use capacities::{Capacities, RigSize};
pub use climate::{CLIMATE_VARIANT, declare_host_properties, host_properties};
pub use cpu_inputs::{InputFrame, input_record};
pub use entity_diagnostic::{EntityDiagnostic, FileProblem, ModelError};
pub use entity_library::{
    CUTOUT_ENTIRE, DefinitionRecord, DefinitionSource, DefinitionTables, DrawnBones, EntityLibrary,
    MAX_ARRAYS, MAX_DEFINITIONS, NO_PALETTE, TextureArray, TextureImage, VariantRecord,
};
pub use entity_pack::{EntityPack, PackEntity};
pub use frame_queries::{FrameQueries, VariantEntry, pose_from_name, pose_name};
pub use impostor_frame::{
    IMPOSTOR_ELEVATIONS, IMPOSTOR_SMALL_HEIGHT, IMPOSTOR_TILE, IMPOSTOR_VIEWS, IMPOSTOR_YAWS,
    ImpostorFrames, ImpostorView,
};
pub use pose_program::{
    ClipTime, EntryInputs, InputLayout, PoseProblem, PoseProgram, PoseProgramError, QueryInput,
};
pub use records::{
    CULL_FULL_RIG_ONLY, CULL_VALID, CULL_VIEWS_SHIFT, CullRecord, HIDEABLE_ENTRIES, MAX_LAYERS,
    STATE_BABY, STATE_DYING, STATE_STOPPED, ScatterEntry, StateRecord, TickRecord, VIEW_FIGURE,
    VIEW_WORLD, f16_up,
};
pub use skin_image::{SKIN_SIDE, SkinError, SkinImage};
pub use slot_records::{RecordRange, SlotRecords};
pub use variant_source::{VARIANT_REGISTRIES, VariantImages, VariantRegistry};
pub use variants::{VariantInfo, VariantKey, VariantTextures, Variants};

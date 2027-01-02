pub const SECTION_SIZE: usize = mcrs_voxel::SectionPos::SIZE;
pub const SECTION_VOLUME: usize = mcrs_voxel::LocalPos::COUNT;
pub const GROUP_QUADS: usize = 32;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Value<const BITS: u32>(u32);

impl<const BITS: u32> Value<BITS> {
    pub const ZERO: Self = Self(0);

    const MAX: u32 = u32::MAX >> (32 - BITS);

    #[must_use]
    pub const fn new(value: u32) -> Option<Self> {
        if value <= Self::MAX {
            Some(Self(value))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn saturating(value: u32) -> Self {
        if value <= Self::MAX {
            Self(value)
        } else {
            Self(Self::MAX)
        }
    }

    #[must_use]
    pub const fn low_bits_of(word: u32) -> Self {
        Self(word & Self::MAX)
    }

    #[must_use]
    pub const fn of_corners<const CORNER: u32>(corners: [Value<CORNER>; 4]) -> Self {
        const { assert!(4 * CORNER == BITS, "four corners do not fill the value") };
        let [first, second, third, fourth] = corners;
        Self(first.0 | second.0 << CORNER | third.0 << (2 * CORNER) | fourth.0 << (3 * CORNER))
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl From<bool> for Value<1> {
    fn from(value: bool) -> Self {
        Self(u32::from(value))
    }
}

impl From<u8> for Value<8> {
    fn from(value: u8) -> Self {
        Self(u32::from(value))
    }
}

impl From<u16> for Value<16> {
    fn from(value: u16) -> Self {
        Self(u32::from(value))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Field<const BITS: u32> {
    pub word: u32,
    pub shift: u32,
}

impl<const BITS: u32> Field<BITS> {
    const fn new(word: u32, shift: u32) -> Self {
        Self { word, shift }
    }

    pub const fn bits(self) -> u32 {
        BITS
    }

    pub const fn max(self) -> u64 {
        Value::<BITS>::MAX as u64
    }

    pub const fn pack(self, value: Value<BITS>) -> u32 {
        value.0 << self.shift
    }

    pub const fn get(self, word: u64) -> u64 {
        (word >> self.shift) & self.max()
    }

    pub fn set(self, words: &mut [u32], value: Value<BITS>) {
        if let Some(word) = words.get_mut(self.word as usize) {
            *word |= self.pack(value);
        }
    }
}

pub const QUAD_X: Field<5> = Field::new(0, 0);
pub const QUAD_Y: Field<5> = Field::new(0, 5);
pub const QUAD_Z: Field<5> = Field::new(0, 10);
pub const QUAD_FACE: Field<3> = Field::new(0, 15);
pub const QUAD_W: Field<4> = Field::new(0, 18);
pub const QUAD_H: Field<4> = Field::new(0, 22);
pub const QUAD_DROP: Field<5> = Field::new(0, 26);
pub const QUAD_FLUID: Field<1> = Field::new(0, 31);

pub const QUAD_FACE_BASE: Field<16> = Field::new(1, 0);

pub const QUAD_WORDS: usize = 2;

const _: () = assert!(
    (12 * SECTION_VOLUME) as u64 <= QUAD_FACE_BASE.max(),
    "a section can hold more faces than a quad can name a place among"
);

pub const FACE_FLUID_SHADE: Field<1> = Field::new(0, 0);
pub const FACE_FLUID: Field<1> = Field::new(0, 1);
pub const FACE_TINT: Field<14> = Field::new(0, 2);
pub const FACE_SPRITE: Field<16> = Field::new(0, 16);
pub const FACE_BLOCK_LIGHT: Field<{ 4 * FACE_LIGHT_CORNER_BITS }> = Field::new(1, 0);
pub const FACE_AO: Field<8> = Field::new(1, 24);
pub const FACE_SKY_LIGHT: Field<{ 4 * FACE_LIGHT_CORNER_BITS }> = Field::new(2, 0);
pub const FACE_AO_HIGH: Field<{ 4 * FACE_AO_CORNER_BITS - FACE_AO.bits() }> = Field::new(2, 24);
pub const FACE_UV: Field<3> = Field::new(2, 28);

pub const FACE_AO_CORNER_BITS: u32 = 3;

pub const FACE_LIGHT_CORNER_BITS: u32 = 6;

pub const FACE_WORDS: usize = 3;

pub const MODEL_X: Field<10> = Field::new(0, 0);
pub const MODEL_Y: Field<10> = Field::new(0, 10);
pub const MODEL_Z: Field<10> = Field::new(0, 20);
pub const MODEL_U: Field<10> = Field::new(1, 0);
pub const MODEL_V: Field<10> = Field::new(1, 10);
pub const MODEL_BLOCK_LIGHT: Field<8> = Field::new(1, 20);
pub const MODEL_TINT: Field<4> = Field::new(1, 28);
pub const MODEL_TINT_HIGH: Field<2> = Field::new(0, 30);
pub const MODEL_SHADE: Field<8> = Field::new(2, 16);
pub const MODEL_SKY_LIGHT: Field<8> = Field::new(2, 24);
pub const MODEL_SPRITE: Field<{ FACE_SPRITE.bits() }> = Field::new(2, 0);

pub const MODEL_OVERHANG: f32 = 2.0;

pub const BOUNDS_LO_X: Field<5> = Field::new(0, 0);
pub const BOUNDS_LO_Y: Field<5> = Field::new(0, 5);
pub const BOUNDS_LO_Z: Field<5> = Field::new(0, 10);
pub const BOUNDS_HI_X: Field<5> = Field::new(0, 15);
pub const BOUNDS_HI_Y: Field<5> = Field::new(0, 20);
pub const BOUNDS_HI_Z: Field<5> = Field::new(0, 25);

pub const MODEL_STEPS: f32 = 32.0;

pub const FLUID_INSET: f32 = 0.001;

pub const FACE_NONE: u32 = 10;

pub const MAX_SPRITES: usize = 1 << FACE_SPRITE.bits();

pub const MAX_SPRITE_ARRAYS: usize = 4;

#[cfg(test)]
struct Layout {
    word: u32,
    shift: u32,
    bits: u32,
}

#[cfg(test)]
impl Layout {
    const fn of<const BITS: u32>(field: Field<BITS>) -> Self {
        Self {
            word: field.word,
            shift: field.shift,
            bits: BITS,
        }
    }
}

#[cfg(test)]
const QUAD_FIELDS: &[(&str, Layout)] = &[
    ("QUAD_X", Layout::of(QUAD_X)),
    ("QUAD_Y", Layout::of(QUAD_Y)),
    ("QUAD_Z", Layout::of(QUAD_Z)),
    ("QUAD_FACE", Layout::of(QUAD_FACE)),
    ("QUAD_W", Layout::of(QUAD_W)),
    ("QUAD_H", Layout::of(QUAD_H)),
    ("QUAD_DROP", Layout::of(QUAD_DROP)),
    ("QUAD_FLUID", Layout::of(QUAD_FLUID)),
    ("QUAD_FACE_BASE", Layout::of(QUAD_FACE_BASE)),
];

#[cfg(test)]
const FACE_FIELDS: &[(&str, Layout)] = &[
    ("FACE_TINT", Layout::of(FACE_TINT)),
    ("FACE_BLOCK_LIGHT", Layout::of(FACE_BLOCK_LIGHT)),
    ("FACE_SKY_LIGHT", Layout::of(FACE_SKY_LIGHT)),
    ("FACE_AO", Layout::of(FACE_AO)),
    ("FACE_AO_HIGH", Layout::of(FACE_AO_HIGH)),
    ("FACE_FLUID", Layout::of(FACE_FLUID)),
    ("FACE_FLUID_SHADE", Layout::of(FACE_FLUID_SHADE)),
    ("FACE_SPRITE", Layout::of(FACE_SPRITE)),
    ("FACE_UV", Layout::of(FACE_UV)),
];

#[cfg(test)]
const MODEL_FIELDS: &[(&str, Layout)] = &[
    ("MODEL_X", Layout::of(MODEL_X)),
    ("MODEL_Y", Layout::of(MODEL_Y)),
    ("MODEL_Z", Layout::of(MODEL_Z)),
    ("MODEL_U", Layout::of(MODEL_U)),
    ("MODEL_V", Layout::of(MODEL_V)),
    ("MODEL_TINT", Layout::of(MODEL_TINT)),
    ("MODEL_TINT_HIGH", Layout::of(MODEL_TINT_HIGH)),
    ("MODEL_BLOCK_LIGHT", Layout::of(MODEL_BLOCK_LIGHT)),
    ("MODEL_SKY_LIGHT", Layout::of(MODEL_SKY_LIGHT)),
    ("MODEL_SHADE", Layout::of(MODEL_SHADE)),
    ("MODEL_SPRITE", Layout::of(MODEL_SPRITE)),
];

#[cfg(test)]
const BOUNDS_FIELDS: &[(&str, Layout)] = &[
    ("BOUNDS_LO_X", Layout::of(BOUNDS_LO_X)),
    ("BOUNDS_LO_Y", Layout::of(BOUNDS_LO_Y)),
    ("BOUNDS_LO_Z", Layout::of(BOUNDS_LO_Z)),
    ("BOUNDS_HI_X", Layout::of(BOUNDS_HI_X)),
    ("BOUNDS_HI_Y", Layout::of(BOUNDS_HI_Y)),
    ("BOUNDS_HI_Z", Layout::of(BOUNDS_HI_Z)),
];

#[cfg(test)]
const GROUPS: &[(&str, &[(&str, Layout)])] = &[
    ("greedy quad", QUAD_FIELDS),
    ("face attribute", FACE_FIELDS),
    ("model vertex", MODEL_FIELDS),
    ("group bounds", BOUNDS_FIELDS),
];

#[cfg(test)]
const FLOATS: &[(&str, f32)] = &[
    ("SECTION_SIZE", SECTION_SIZE as f32),
    ("MODEL_OVERHANG", MODEL_OVERHANG),
    ("MODEL_STEPS", MODEL_STEPS),
    ("FLUID_INSET", FLUID_INSET),
];

#[cfg(test)]
const COUNTS: &[(&str, u32)] = &[
    ("QUAD_WORDS", QUAD_WORDS as u32),
    ("FACE_WORDS", FACE_WORDS as u32),
    ("FACE_AO_CORNER_BITS", FACE_AO_CORNER_BITS),
    ("FACE_LIGHT_CORNER_BITS", FACE_LIGHT_CORNER_BITS),
    ("FACE_NONE", FACE_NONE),
];

#[cfg(test)]
struct LayoutField {
    name: &'static str,
    ty: &'static str,
}

#[cfg(test)]
const GROUP_FIELDS: &[LayoutField] = &[
    LayoutField {
        name: "quad_base",
        ty: "u32",
    },
    LayoutField {
        name: "quad_count",
        ty: "u32",
    },
    LayoutField {
        name: "section",
        ty: "u32",
    },
    LayoutField {
        name: "face",
        ty: "u32",
    },
    LayoutField {
        name: "bounds",
        ty: "u32",
    },
];

#[cfg(test)]
fn wgsl_fields() -> String {
    let mut out = String::new();
    let mut group = "";
    for (name, field) in GROUPS.iter().flat_map(|(_, fields)| fields.iter()) {
        let prefix = name.split_once('_').map_or(*name, |(head, _)| head);
        if prefix != group {
            if !group.is_empty() {
                out.push('\n');
            }
            group = prefix;
        }
        out.push_str(&format!("const {name}_WORD: u32 = {}u;\n", field.word));
        out.push_str(&format!("const {name}_SHIFT: u32 = {}u;\n", field.shift));
        out.push_str(&format!("const {name}_BITS: u32 = {}u;\n", field.bits));
    }
    out.push('\n');
    for (name, value) in COUNTS {
        out.push_str(&format!("const {name}: u32 = {value}u;\n"));
    }
    out.push('\n');
    for (name, value) in FLOATS {
        out.push_str(&format!("const {name}: f32 = {value:?};\n"));
    }
    out.push_str("\nstruct Group {\n");
    for field in GROUP_FIELDS {
        out.push_str(&format!("    {}: {},\n", field.name, field.ty));
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
fn rust_group() -> String {
    let mut out = String::from(
        "#[derive(Copy, Clone, Default, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]\n\
#[repr(C)]\npub struct Group {\n",
    );
    for field in GROUP_FIELDS {
        out.push_str(&format!("    pub {}: {},\n", field.name, field.ty));
    }
    out.push_str("}\n");
    out
}

#[cfg(test)]
fn bless_or_check(path: &std::path::Path, generated: &str) {
    if std::env::var("MCRS_BLESS").is_ok_and(|value| value == "1") {
        std::fs::write(path, generated).expect("cannot rewrite the generated file");
        return;
    }
    let checked_in = std::fs::read_to_string(path).unwrap_or_default();
    assert_eq!(
        checked_in,
        generated,
        "{} is stale; rerun with MCRS_BLESS=1 to rewrite it",
        path.display()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generated_field_header_matches_the_field_table() {
        let root = std::path::Path::new(".");
        bless_or_check(
            &std::fs::canonicalize("../../../..").unwrap().join(
                "crates/render/world/mcrs_minecraft_render_layout/src/shaders/include/fields.wesl",
            ),
            &wgsl_fields(),
        );
        bless_or_check(&root.join("src/group.rs"), &rust_group());
        assert_eq!(
            std::mem::size_of::<crate::Group>(),
            GROUP_FIELDS.len() * std::mem::size_of::<u32>(),
            "Group size must match GROUP_FIELDS"
        );
    }

    #[test]
    fn a_value_too_wide_for_its_field_is_refused() {
        assert_eq!(
            [7, 8].map(|face| Value::<3>::new(face).map(|face| QUAD_FACE.pack(face))),
            [Some(7 << QUAD_FACE.shift), None]
        );
    }

    #[test]
    fn a_model_coordinate_reaches_the_overhang_on_both_sides() {
        let far = (SECTION_SIZE as f32 + MODEL_OVERHANG + MODEL_OVERHANG) * MODEL_STEPS;
        assert!(
            far <= MODEL_X.max() as f32,
            "a model quad hanging {MODEL_OVERHANG} blocks past a section does not fit the field"
        );
    }

    #[test]
    fn a_group_box_reaches_the_overhang_on_both_sides() {
        let far = SECTION_SIZE as f32 + MODEL_OVERHANG + MODEL_OVERHANG;
        assert!(far <= BOUNDS_HI_X.max() as f32);
    }

    #[test]
    fn no_field_of_a_word_overlaps_another() {
        for (value, fields) in GROUPS {
            let mut taken = [0u64; 4];
            for (_, field) in *fields {
                let bits = ((1u64 << field.bits) - 1) << field.shift;
                let word = &mut taken[field.word as usize];
                assert_eq!(
                    *word & bits,
                    0,
                    "{value} packs two fields into the same bits of word {}",
                    field.word
                );
                assert!(
                    field.shift + field.bits <= 32,
                    "{value} has a field running off the end of word {}",
                    field.word
                );
                *word |= bits;
            }
        }
    }
}

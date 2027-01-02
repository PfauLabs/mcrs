use mcrs_minecraft_mesh_format::pack::{FACE_WORDS, SECTION_VOLUME, Value};
use mcrs_minecraft_mesh_format::tint::{BIOME_TINTS, Tint, WHITE};

pub(crate) struct TintPalette {
    colors: Vec<u32>,
    last: [u16; Tint::COUNT],
    cells: Box<[[u16; SECTION_VOLUME]; BIOME_TINTS.len()]>,
}

impl TintPalette {
    pub(crate) fn new() -> Self {
        Self {
            colors: Vec::new(),
            last: [0; Tint::COUNT],
            cells: Box::new([[0; SECTION_VOLUME]; BIOME_TINTS.len()]),
        }
    }

    pub(crate) fn clear(&mut self) {
        if self.colors.is_empty() {
            return;
        }
        self.colors.clear();
        self.last = [0; Tint::COUNT];
        *self.cells = [[0; SECTION_VOLUME]; BIOME_TINTS.len()];
    }

    pub(crate) fn index(
        &mut self,
        tint: Tint,
        cell: usize,
        color: impl FnOnce() -> u32,
    ) -> Value<14> {
        let index = self.place(tint, cell, color);
        Value::new(u32::from(index)).unwrap_or(Value::ZERO)
    }

    fn place(&mut self, tint: Tint, cell: usize, color: impl FnOnce() -> u32) -> u16 {
        if tint == Tint::None {
            return 0;
        }
        let kind = tint.index() as usize;
        let mut known = self
            .cells
            .get_mut(kind - 1)
            .and_then(|cells| cells.get_mut(cell));
        if let Some(&mut index) = known.as_deref_mut()
            && index != 0
        {
            return index;
        }
        let color = color();
        if color == WHITE {
            return 0;
        }
        let Some(last) = self.last.get_mut(kind) else {
            return 0;
        };
        if last
            .checked_sub(1)
            .and_then(|at| self.colors.get(usize::from(at)))
            != Some(&color)
        {
            self.colors.push(color);
            *last = self.colors.len() as u16;
        }
        if let Some(known) = known {
            *known = *last;
        }
        *last
    }

    pub(crate) fn face_count(&self) -> usize {
        self.colors.chunks(FACE_WORDS).len()
    }

    pub(crate) fn faces(&self) -> impl ExactSizeIterator<Item = [u32; FACE_WORDS]> {
        (0..self.face_count()).rev().map(|face| {
            std::array::from_fn(|word| {
                let index = face * FACE_WORDS + (FACE_WORDS - 1 - word);
                self.colors.get(index).copied().unwrap_or(WHITE)
            })
        })
    }
}

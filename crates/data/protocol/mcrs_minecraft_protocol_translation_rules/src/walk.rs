use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::wire::VarInt;
use mcrs_minecraft_protocol_layout::{
    IdKind, Layout, LayoutError, Layouts, Leaf, TextForm, Visit, Visited, Walker,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, MALFORMED, Remap, Remaps, SoundHolder, TranslateError, sound_holder,
};

use crate::stack::{StackRules, Stacks};
use crate::text::Hovers;

struct Failed(TranslateError);

impl From<LayoutError> for Failed {
    fn from(_: LayoutError) -> Self {
        Self(MALFORMED)
    }
}

impl From<TranslateError> for Failed {
    fn from(error: TranslateError) -> Self {
        Self(error)
    }
}

struct Leaves<'w, 'a, 'e, 's> {
    editor: &'w mut Editor<'a, 'e>,
    hovers: &'w Hovers,
    rules: &'w StackRules,
    stacks: Stacks<'s>,
    degraded: &'w mut u64,
}

pub(crate) fn walk(
    layouts: &Layouts,
    layout: &Layout,
    hovers: &Hovers,
    rules: &StackRules,
    stacks: Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<u64, TranslateError> {
    let body = editor.rest();
    let mut degraded = 0u64;
    Walker::new(
        layouts.stacks,
        Leaves {
            editor,
            hovers,
            rules,
            stacks,
            degraded: &mut degraded,
        },
    )
    .body(layout, body)
    .map_err(|Failed(error)| error)?;
    Ok(degraded)
}

fn remap(remaps: &Remaps, kind: IdKind) -> &Remap {
    match kind {
        IdKind::Block => &remaps.block,
        IdKind::BlockState => &remaps.block_state,
        IdKind::Item => &remaps.item,
        IdKind::EntityType => &remaps.entity_type,
        IdKind::SoundEvent => &remaps.sound_event,
        IdKind::ParticleType => &remaps.particle_type,
        IdKind::Menu => &remaps.menu,
        IdKind::MobEffect => &remaps.mob_effect,
    }
}

impl Leaves<'_, '_, '_, '_> {
    fn holder(&mut self, kind: IdKind, input: &[u8]) -> Result<Visited, TranslateError> {
        let mut peek = input;
        if VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0 == 0 {
            return Ok(Visited::Skipped);
        }
        let e = &mut *self.editor;
        let holder = e.read::<VarInt>()?;
        let id = u32::try_from(holder.value().0.wrapping_sub(1)).map_err(|_| MALFORMED)?;
        let remap = remap(self.stacks.remaps(), kind);
        let mapped = if kind == IdKind::SoundEvent {
            sound_holder(remap, id)?
        } else {
            let target = remap.wire(id)?;
            SoundHolder::Id(target.checked_add(1).ok_or(TranslateError::Internal)?)
        };
        if mapped != SoundHolder::Id(holder.value().0) {
            e.replace(&holder, &mapped)?;
        }
        if matches!(mapped, SoundHolder::Direct(_)) {
            *self.degraded = self.degraded.saturating_add(1);
        }
        Ok(Visited::Read)
    }
}

impl<'a> Visit<'a> for Leaves<'_, 'a, '_, '_> {
    type Error = Failed;

    fn leaf(&mut self, leaf: Leaf, input: &mut &'a [u8]) -> Result<Visited, Failed> {
        self.editor.read_to(input)?;
        let visited = match leaf {
            Leaf::Text(TextForm::Component) => {
                let text = self.editor.read::<WireNbt>()?;
                let count = self.hovers.text(self.editor, &text)?;
                *self.degraded = self.degraded.saturating_add(count);
                Visited::Read
            }
            Leaf::Text(TextForm::Json) => {
                let count = self.hovers.json_text(self.editor)?;
                *self.degraded = self.degraded.saturating_add(count);
                Visited::Read
            }
            Leaf::Text(TextForm::Dialog) => {
                let count = self.hovers.dialog_nbt(self.editor)?;
                *self.degraded = self.degraded.saturating_add(count);
                Visited::Read
            }
            Leaf::Id(kind) => {
                let remap = remap(self.stacks.remaps(), kind);
                self.editor.map_var_int(remap)?;
                Visited::Read
            }
            Leaf::IdHolder(kind, _) => self.holder(kind, input)?,
            Leaf::Stack => {
                (self.rules.stack)(&mut self.stacks, self.editor)?;
                Visited::Read
            }
            Leaf::Template => {
                (self.rules.template)(&mut self.stacks, self.editor)?;
                Visited::Read
            }
            Leaf::EntityData(_) => return Err(Failed(TranslateError::Unsupported)),
        };
        if visited == Visited::Read {
            *input = self.editor.rest();
        }
        Ok(visited)
    }
}

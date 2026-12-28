use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::wire::VarInt;
use mcrs_minecraft_protocol_layout::{
    IdKind, Layout, LayoutError, Layouts, Leaf, TextForm, Visit, Visited, Walker,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, MALFORMED, Remap, Remaps, SoundHolder, TranslateError, sound_holder,
};

use crate::particles::replace_holder;
use crate::stack::{StackRules, Stacks};
use crate::text::NbtRules;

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
    nbt_rules: &'w NbtRules,
    rules: &'w StackRules,
    stacks: Stacks<'s>,
    degraded: &'w mut u64,
}

pub(crate) fn walk(
    layouts: &Layouts,
    layout: &Layout,
    nbt_rules: &NbtRules,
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
            nbt_rules,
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
        let direct = replace_holder(e, &holder, mapped)?;
        *self.degraded = self.degraded.saturating_add(u64::from(direct));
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
                let count = self.nbt_rules.text(self.editor, &text)?;
                *self.degraded = self.degraded.saturating_add(count);
                Visited::Read
            }
            Leaf::Text(TextForm::Json) => {
                let count = self.nbt_rules.json_text(self.editor)?;
                *self.degraded = self.degraded.saturating_add(count);
                Visited::Read
            }
            Leaf::Text(TextForm::Dialog) => {
                let count = self.nbt_rules.dialog_nbt(self.editor)?;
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
                self.rules.down(&mut self.stacks, self.editor)?;
                Visited::Read
            }
            Leaf::Template => {
                self.rules.template_down(&mut self.stacks, self.editor)?;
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

use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_772, DataComponentType,
};
use mcrs_minecraft_item_shape::SHAPES_772;
use mcrs_minecraft_item_shape::{
    Cut, IdForm, NameTable, NodeId, Patch, ShapeError, Token, WireCheck, WireSink,
};
use mcrs_minecraft_item_stack_wire::{STACK_COMPONENTS_LEVEL, scan_wire};
use mcrs_minecraft_item_table::DEFAULT_PATCHES_771;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::{
    Direction, Editor, Frame, Malformed, Part, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, CreativeTarget, Ctx, Handled, StackForm, StackRules, StackSplice, Stacks,
    TagForm, creative_slot, splice_required, splice_stack,
};

use crate::body;

pub(crate) static RULES: StackRules = StackRules {
    stack: down,
    template: template_down,
    required: required_down,
    slot_display,
    component: |remaps, source| remaps.data_component_type.get(source),
    tags: TagForm::Name,
    advancement: AdvancementPosition::InDisplay,
    text: |e, field| body::HOVERS.text(e, field),
};

pub(crate) fn creative_slot_packet(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(&c.hop.up, &[], &mut session.counters.pruned);
    creative_slot(
        &mut stacks,
        &mut session.edits,
        &mut session.scratch,
        CreativeTarget {
            packet: newer_serverbound::SET_CREATIVE_MODE_SLOT,
            source: &SHAPES_772,
            shapes: &SHAPES_772,
        },
        frame.body,
        &mut c.out,
        up,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_772, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    translate(Direction::Down, StackForm::Stack, stacks, editor)
}

pub(crate) fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    translate(Direction::Down, StackForm::Template, stacks, editor)
}

pub(crate) fn up(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let stack = editor.span(|editor| translate(Direction::Up, StackForm::Stack, stacks, editor))?;
    editor.check(&stack, whole_stack)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES_772, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(TranslateError::Malformed(Malformed::Stack))
    }
}

fn required_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    splice_required(
        stacks,
        Some(&DEFAULT_PATCHES_771),
        &SHAPES_772,
        editor,
        scratch,
        |core, input| {
            let mut splice = Splice::new(Direction::Down, core);
            SHAPES_772.patch(input, STACK_COMPONENTS_LEVEL, &mut splice)
        },
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Nbt,
    Holder,
}

fn translate(
    hop: Direction,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let table = match hop {
        Direction::Down => Some(&DEFAULT_PATCHES_771),
        Direction::Up => None,
    };
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, table, editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        let mut splice = Splice::new(hop, core);
        SHAPES_772.patch(input, STACK_COMPONENTS_LEVEL, &mut splice)
    })?;
    editor.read_to(rest).map(drop)
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Direction,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(hop: Direction, core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self { core, hop }
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        if self.hop == Direction::Up {
            return None;
        }
        match DATA_COMPONENT_TYPE_772.key(u32::from(component.0))? {
            DataComponentType::BlockEntityData
            | DataComponentType::EntityData
            | DataComponentType::BucketEntityData => Some(Special::Nbt),
            DataComponentType::UseRemainder
            | DataComponentType::ChargedProjectiles
            | DataComponentType::BundleContents
            | DataComponentType::Container => Some(Special::Holder),
            _ => None,
        }
    }

    fn rewrite_nbt(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let mut dropped = 0;
        self.core
            .rewrite_nbt(walk, root, input, level, |compound| {
                dropped = body::compound_keys(compound);
            })?;
        self.core.count(dropped);
        Ok(())
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Part<'a, ()>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        let components = &self.core.remaps().data_component_type;
        let Some(target) = components.get(source) else {
            return Err(self.core.fail(TranslateError::MissingMapping {
                domain: components.domain(),
                id: source,
            }));
        };
        if self.hop == Direction::Down {
            self.core.mention(target);
        }
        self.core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some()
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match self.special(component) {
            Some(Special::Holder) => {
                self.core
                    .holder(walk, root, input, level, |core, input, level| {
                        SHAPES_772.patch(input, level, &mut Splice::new(Direction::Down, core))
                    })
            }
            Some(Special::Nbt) => self.rewrite_nbt(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, count: Part<'a, ()>, kept: u32) -> Result<(), ShapeError> {
        self.core.recount(count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        self.core.count(1);
        self.core.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop {
            Direction::Down => self
                .core
                .text(token, |e, field| body::HOVERS.text(e, field)),
            Direction::Up => Ok(()),
        }
    }
}

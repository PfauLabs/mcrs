use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::StackSite;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;

use crate::stack::{Count, StackForm, StackSplice};

pub struct ComponentAt<'w, 'i, 'a> {
    pub walk: WireCheck<'w>,
    pub component: ComponentType,
    pub root: NodeId,
    pub input: &'i mut &'a [u8],
    pub level: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    Yes,
    No,
}

pub trait ComponentRule<'a>: Sized {
    fn component(
        &mut self,
        _core: &mut StackSplice<'_, 'a, '_>,
        _at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Taken, ShapeError> {
        Ok(Taken::No)
    }

    fn stack(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        site: StackSite<'a>,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let form = match site {
            StackSite::Wire(_) => StackForm::Stack,
            StackSite::Template | StackSite::Slot(_) => StackForm::Template,
        };
        core.nested(form, input, level)
    }

    fn header(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        raw: i32,
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        core.retarget_component(raw, token)
    }

    fn predicate(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        id: i32,
        _start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        core.predicate(id, token)
    }

    fn recount(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        count: Count<'a>,
        kept: u32,
    ) -> Result<(), ShapeError> {
        core.recount(count, kept)
    }

    fn saved(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        node: NodeId,
        nbt: Token<'a>,
    ) -> Result<SavedNbt, ShapeError> {
        core.saved_nbt(node, nbt)
    }
}

pub struct HopSink<'s, 'c, 'a, 'e, H> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: &'s mut H,
}

impl<'s, 'c, 'a, 'e, H: ComponentRule<'a>> HopSink<'s, 'c, 'a, 'e, H> {
    pub fn new(core: &'s mut StackSplice<'c, 'a, 'e>, hop: &'s mut H) -> Self {
        Self { core, hop }
    }
}

pub fn hop_patch<'a, H: ComponentRule<'a>>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
    mut hop: H,
) -> Result<(), ShapeError> {
    let shapes = &core.remaps().from.stacks;
    shapes.patch(input, level, &mut HopSink::new(core, &mut hop))
}

impl<'a, H: ComponentRule<'a>> WireSink<'a> for HopSink<'_, '_, 'a, '_, H> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn predicate(
        &mut self,
        id: i32,
        start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        self.hop.predicate(self.core, id, start, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.hop.header(self.core, raw, token)
    }

    fn stack(
        &mut self,
        _walk: WireCheck<'_>,
        site: StackSite<'a>,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        self.hop.stack(self.core, site, input, level)
    }

    fn takes(&self, _component: ComponentType) -> bool {
        true
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.core.filters(component) {
            return self.core.filter(walk, component, root, input, level);
        }
        let at = ComponentAt {
            walk,
            component,
            root,
            input: &mut *input,
            level,
        };
        if self.hop.component(self.core, at)? == Taken::Yes {
            return Ok(());
        }
        match self.core.nbt_component(component) {
            Some(nbt) => self.core.convert_nbt(nbt, walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        self.hop.saved(self.core, node, nbt)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        self.hop.recount(self.core, count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        self.core.cut(from, to, kind)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.core.text(token)
    }
}

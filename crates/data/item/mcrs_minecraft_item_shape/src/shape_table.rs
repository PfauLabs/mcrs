use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::name_lookup::NameLookup;
use crate::saved::Saved;
use crate::saved_seed::SavedSeed;
use crate::shape::NodeId;
use crate::shape::Root;
use crate::shape::Shape;
use crate::shape::WireRead;
use crate::shape_error::ShapeError;
use crate::value_reader::ValueReader;
use crate::wire_check::WireCheck;
use crate::wire_writer::WireWriter;

#[derive(Clone, Copy, Debug)]
pub struct ShapeTable<'t> {
    nodes: &'t [Shape],
    components: &'t [Root],
    predicates: &'t [NodeId],
}

impl<'t> ShapeTable<'t> {
    #[must_use]
    pub const fn new(nodes: &'t [Shape], components: &'t [Root], predicates: &'t [NodeId]) -> Self {
        Self {
            nodes,
            components,
            predicates,
        }
    }

    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&'t Shape> {
        self.nodes.get(usize::from(id.0))
    }

    #[must_use]
    pub fn component_root(&self, component: ComponentType) -> Option<NodeId> {
        self.components
            .get(usize::from(component.0))
            .map(|root| root.node)
    }

    #[must_use]
    pub fn predicate_root(&self, predicate: u16) -> Option<NodeId> {
        self.predicates.get(usize::from(predicate)).copied()
    }

    #[must_use]
    pub fn component_count(&self) -> usize {
        self.components.len()
    }

    #[must_use]
    pub fn predicate_count(&self) -> usize {
        self.predicates.len()
    }

    pub fn check<'a>(
        &self,
        component: ComponentType,
        input: &mut &'a [u8],
        value_level: u32,
    ) -> Result<&'a [u8], ShapeError> {
        let root = self
            .component_root(component)
            .ok_or(ShapeError::UnknownComponentType(i32::from(component.0)))?;
        let start = *input;
        WireCheck::new(
            self.nodes,
            self.components,
            self.predicates.len(),
            component,
        )
        .value(root, input, value_level)?;
        let used = start.len() - input.len();
        Ok(start.get(..used).unwrap_or_default())
    }

    pub fn read_wire<L: NameLookup>(
        &self,
        component: ComponentType,
        input: &mut &[u8],
        value_level: u32,
        names: &L,
        value: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let mut checked = self.check(component, input, value_level)?;
        let root = self.root(component)?;
        value
            .try_reserve(checked.len())
            .map_err(|_| ShapeError::Malformed)?;
        let start = value.len();
        let read = ValueReader::new(
            self.nodes,
            self.components,
            self.predicates,
            component,
            names,
        )
        .value(root.node, &mut checked, value);
        match read {
            Ok(()) if checked.is_empty() => Ok(()),
            Ok(()) => {
                value.truncate(start);
                Err(ShapeError::BadShape(component))
            }
            Err(error) => {
                value.truncate(start);
                Err(error)
            }
        }
    }

    pub fn write_wire<L: NameLookup>(
        &self,
        component: ComponentType,
        value: &[u8],
        names: &L,
        output: &mut Vec<u8>,
    ) -> Result<(), ShapeError> {
        let root = self.root(component)?;
        if root.wire == WireRead::Copy {
            output.extend_from_slice(value);
            return Ok(());
        }
        let start = output.len();
        let mut input = value;
        let written = WireWriter::new(
            self.nodes,
            self.components,
            self.predicates,
            component,
            names,
        )
        .value(root.node, &mut input, output);
        match written {
            Ok(()) if input.is_empty() => Ok(()),
            Ok(()) => {
                output.truncate(start);
                Err(ShapeError::BadShape(component))
            }
            Err(error) => {
                output.truncate(start);
                Err(error)
            }
        }
    }

    #[must_use]
    pub fn saved<'a, L: NameLookup>(
        &'a self,
        component: ComponentType,
        value: &'a [u8],
        names: &'a L,
    ) -> Option<Saved<'a, L>> {
        Saved::new(
            self.nodes,
            self.components,
            self.predicates,
            component,
            value,
            names,
        )
    }

    #[must_use]
    pub fn saved_seed<'a, L: NameLookup>(
        &'a self,
        component: ComponentType,
        names: &'a L,
        output: &'a mut Vec<u8>,
    ) -> Option<SavedSeed<'a, L>> {
        SavedSeed::new(
            self.nodes,
            self.components,
            self.predicates,
            component,
            names,
            output,
        )
    }

    fn root(&self, component: ComponentType) -> Result<&'t Root, ShapeError> {
        self.components
            .get(usize::from(component.0))
            .ok_or(ShapeError::UnknownComponentType(i32::from(component.0)))
    }
}

use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::shape::Bare;
use crate::shape::Field;
use crate::shape::NodeId;
use crate::shape::Root;
use crate::shape::RootId;
use crate::shape::Shape;
use crate::shape_error::ShapeError;
use mcrs_minecraft_nbt::Budget;

use crate::wire_check::CheckOnly;
use crate::wire_check::WireCheck;
use crate::wire_check::WireSink;

#[derive(Clone, Copy, Debug)]
pub struct ShapeTable<'t> {
    nodes: &'t [Shape],
    components: &'t [Root],
    predicates: &'t [NodeId],
    named: &'t [NodeId],
}

impl<'t> ShapeTable<'t> {
    #[must_use]
    pub const fn new(
        nodes: &'t [Shape],
        components: &'t [Root],
        predicates: &'t [NodeId],
        named: &'t [NodeId],
    ) -> Self {
        Self {
            nodes,
            components,
            predicates,
            named,
        }
    }

    #[must_use]
    pub fn node(&self, id: NodeId) -> Option<&'t Shape> {
        self.nodes.get(usize::from(id.0))
    }

    fn peeled(&self, mut node: NodeId) -> Option<(NodeId, &'t Shape)> {
        for _ in 0..=self.node_count() {
            match self.node(node)? {
                Shape::Optional(item) => node = *item,
                shape => return Some((node, shape)),
            }
        }
        None
    }

    #[must_use]
    pub fn bare_node(&self, fields: &[Field], bare: Bare) -> Option<NodeId> {
        let field = fields.get(usize::from(bare.field()))?;
        let (node, shape) = self.peeled(field.shape)?;
        match (bare, shape) {
            (Bare::Value(_), _) => Some(node),
            (Bare::Element(_), Shape::List { item, .. }) => Some(*item),
            (Bare::Element(_), _) => None,
        }
    }

    #[must_use]
    pub fn bare_is_compound(&self, fields: &[Field], bare: Bare) -> bool {
        matches!(bare, Bare::Element(_))
            || self.bare_node(fields, bare).is_some_and(|node| {
                matches!(self.node(node), Some(Shape::Text | Shape::Map { .. }))
            })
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
    pub fn root_node(&self, root: RootId) -> Option<NodeId> {
        match root {
            RootId::Component(component) => self.component_root(component),
            RootId::Predicate(predicate) => self.predicate_root(predicate),
            RootId::Named(named) => self.named.get(usize::from(named)).copied(),
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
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
        budget: &mut Budget,
    ) -> Result<&'a [u8], ShapeError> {
        let root = self
            .component_root(component)
            .ok_or(ShapeError::UnknownComponentType(i32::from(component.0)))?;
        let start = *input;
        WireCheck::new(self.nodes, self.components, self.predicates, component).nested(
            root,
            input,
            value_level,
            &mut CheckOnly(budget),
        )?;
        let used = start.len() - input.len();
        Ok(start.get(..used).unwrap_or_default())
    }

    pub fn patch<'a, S: WireSink<'a>>(
        &self,
        input: &mut &'a [u8],
        components_level: u32,
        sink: &mut S,
    ) -> Result<(), ShapeError> {
        WireCheck::new(
            self.nodes,
            self.components,
            self.predicates,
            ComponentType(0),
        )
        .patch(input, components_level, sink)
    }

    pub fn root(&self, component: ComponentType) -> Result<&'t Root, ShapeError> {
        self.components
            .get(usize::from(component.0))
            .ok_or(ShapeError::UnknownComponentType(i32::from(component.0)))
    }
}

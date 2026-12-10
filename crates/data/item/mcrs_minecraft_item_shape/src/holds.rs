use mcrs_minecraft_item_component_key::component_type::ComponentType;
use serde::Serialize;

use crate::value_ref::ValueRef;

pub trait Values {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>>;
}

pub trait Typed<'a>: Sized {
    const TYPE: ComponentType;

    fn read(value: ValueRef<'a>) -> Option<Self>;
}

pub trait TypedWrite<'a>: Typed<'a> + Serialize {}

pub trait Holds<'a, T> {
    fn get(&'a self) -> Option<T>;
}

impl<'a, H: Values, T: Typed<'a>> Holds<'a, T> for H {
    fn get(&'a self) -> Option<T> {
        T::read(self.value(T::TYPE)?)
    }
}

pub struct NoComponents;

impl Values for NoComponents {
    fn value(&self, _component: ComponentType) -> Option<ValueRef<'_>> {
        None
    }
}

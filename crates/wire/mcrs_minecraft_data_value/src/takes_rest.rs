use std::marker::PhantomData;

pub trait TakesRest {}

pub struct FlattenedField<T>(PhantomData<T>);

pub trait LeavesRest {
    const TAKES_REST: bool = false;
}

impl<T> LeavesRest for FlattenedField<T> {}

impl<T: TakesRest> FlattenedField<T> {
    pub const TAKES_REST: bool = true;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuOrder {
    Ascending,
    Descending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MenuRange {
    pub start: u16,
    pub end: u16,
    pub order: MenuOrder,
}

impl MenuRange {
    #[must_use]
    pub(crate) const fn new(start: u16, end: u16, order: MenuOrder) -> Self {
        Self { start, end, order }
    }

    pub fn iter(self) -> impl Iterator<Item = u16> {
        let mut indices = self.start..self.end;
        core::iter::from_fn(move || match self.order {
            MenuOrder::Ascending => indices.next(),
            MenuOrder::Descending => indices.next_back(),
        })
    }
}

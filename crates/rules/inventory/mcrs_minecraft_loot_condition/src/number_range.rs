use core::cmp::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NumberRange<P> {
    Point(P),
    Bounds { min: Option<P>, max: Option<P> },
}

impl<P> NumberRange<P> {
    pub(crate) fn providers(&self) -> impl Iterator<Item = &P> {
        let (first, second) = match self {
            NumberRange::Point(point) => (Some(point), None),
            NumberRange::Bounds { min, max } => (min.as_ref(), max.as_ref()),
        };
        first.into_iter().chain(second)
    }

    pub(crate) fn is_unbounded(&self) -> bool {
        matches!(
            self,
            NumberRange::Bounds {
                min: None,
                max: None,
            }
        )
    }

    pub(crate) fn contains<V: PartialOrd + Copy>(
        &self,
        value: V,
        mut read: impl FnMut(&P) -> V,
    ) -> bool {
        let (min, max) = match self {
            NumberRange::Point(point) => return value == read(point),
            NumberRange::Bounds { min, max } => (min, max),
        };
        if let Some(min) = min
            && value.partial_cmp(&read(min)) == Some(Ordering::Less)
        {
            return false;
        }
        max.as_ref()
            .is_none_or(|max| value.partial_cmp(&read(max)) != Some(Ordering::Greater))
    }
}

use crate::Profile;

pub(crate) trait EntityForm: Clone + 'static {
    const NEUTRAL: Option<&'static Self> = None;

    fn borrow_static(&'static self) -> Self {
        self.clone()
    }
}

impl EntityForm for Profile {}

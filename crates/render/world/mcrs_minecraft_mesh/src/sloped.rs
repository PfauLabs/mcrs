pub(crate) struct Sloped {
    pub(crate) cell: [i32; 3],
    pub(crate) corners: [f32; 4],
    pub(crate) flow: Option<f32>,
}

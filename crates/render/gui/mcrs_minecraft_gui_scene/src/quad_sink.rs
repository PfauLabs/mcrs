use mcrs_minecraft_font::AtlasObject;

use crate::gui_quad::GuiQuad;

pub trait QuadSink: Extend<GuiQuad> {
    fn push(&mut self, quad: GuiQuad);

    fn push_object(&mut self, object: AtlasObject) -> usize;

    fn written(&self) -> usize;

    fn since_mut(&mut self, start: usize) -> &mut [GuiQuad];
}

impl QuadSink for Vec<GuiQuad> {
    fn push(&mut self, quad: GuiQuad) {
        Vec::push(self, quad);
    }

    fn push_object(&mut self, _object: AtlasObject) -> usize {
        0
    }

    fn written(&self) -> usize {
        self.len()
    }

    fn since_mut(&mut self, start: usize) -> &mut [GuiQuad] {
        self.get_mut(start..).unwrap_or_default()
    }
}

pub struct QuadWriter<'a> {
    quads: &'a mut Vec<GuiQuad>,
    objects: &'a mut Vec<AtlasObject>,
}

impl<'a> QuadWriter<'a> {
    pub(crate) fn new(quads: &'a mut Vec<GuiQuad>, objects: &'a mut Vec<AtlasObject>) -> Self {
        Self { quads, objects }
    }
}

impl Extend<GuiQuad> for QuadWriter<'_> {
    fn extend<Quads: IntoIterator<Item = GuiQuad>>(&mut self, quads: Quads) {
        self.quads.extend(quads);
    }
}

impl QuadSink for QuadWriter<'_> {
    fn push(&mut self, quad: GuiQuad) {
        Vec::push(self.quads, quad);
    }

    fn push_object(&mut self, object: AtlasObject) -> usize {
        let index = self.objects.len();
        self.objects.push(object);
        index
    }

    fn written(&self) -> usize {
        self.quads.len()
    }

    fn since_mut(&mut self, start: usize) -> &mut [GuiQuad] {
        QuadSink::since_mut(self.quads, start)
    }
}

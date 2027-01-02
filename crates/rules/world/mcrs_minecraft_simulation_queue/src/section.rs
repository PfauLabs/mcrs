use mcrs_voxel::SectionPos;

pub(crate) type SectionOrder = (i32, i32, i32);

pub(crate) fn section_order(section: SectionPos) -> SectionOrder {
    (section.x, section.z, section.y)
}

pub(crate) fn section_at(order: SectionOrder) -> SectionPos {
    let (x, z, y) = order;
    SectionPos::new(x, y, z)
}

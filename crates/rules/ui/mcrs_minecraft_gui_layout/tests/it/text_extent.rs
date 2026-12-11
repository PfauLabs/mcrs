use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_layout::{text_line_extent, text_lines_extent};

#[test]
fn a_one_line_text_is_its_width_up_to_its_limit_and_one_line_high() {
    assert_eq!(text_line_extent(80, None), GuiExtent::new(80, 9));
    assert_eq!(text_line_extent(80, Some(50)), GuiExtent::new(50, 9));
}

#[test]
fn a_multi_line_text_is_its_widest_line_by_its_line_count() {
    assert_eq!(text_lines_extent([30, 50, 10]), GuiExtent::new(50, 27));
    assert_eq!(text_lines_extent([]), GuiExtent::new(0, 0));
}

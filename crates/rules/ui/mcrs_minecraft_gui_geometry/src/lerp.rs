pub fn lerp(t: f32, start: i32, end: i32) -> f32 {
    let start = start as f32;
    start + t * (end as f32 - start)
}

use std::iter::successors;

use bevy::math::IVec2;

pub(crate) fn tile_corners(first: IVec2, end: IVec2, size: IVec2) -> impl Iterator<Item = IVec2> {
    steps(first.y, end.y, size.y)
        .flat_map(move |y| steps(first.x, end.x, size.x).map(move |x| IVec2::new(x, y)))
}

fn steps(first: i32, end: i32, size: i32) -> impl Iterator<Item = i32> {
    successors(Some(first), move |at| {
        at.checked_add(size).filter(|next| next > at)
    })
    .take_while(move |at| *at < end)
}

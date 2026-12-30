use glam::DVec3;

use crate::CLIP;

#[must_use]
pub fn normalized(vector: DVec3) -> DVec3 {
    let length = vector.length();
    if length < CLIP {
        DVec3::ZERO
    } else {
        vector / length
    }
}

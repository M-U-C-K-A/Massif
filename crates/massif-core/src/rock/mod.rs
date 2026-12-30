//! Rocks made as objects: spikes and boulders from a few settings, laid in
//! blocks to be placed and painted on a map.

pub mod boulder;
mod burst;
pub mod masonry;
mod spires;
mod split;
pub mod strew;
mod weather;

pub(crate) type V3 = [f32; 3];

#[inline]
pub(crate) fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(crate) fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 1e-6 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 1.0, 0.0] }
}

#[cfg(test)]
mod boulder_tests;

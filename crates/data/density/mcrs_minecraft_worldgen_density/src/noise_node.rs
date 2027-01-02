use glam::{IVec3, UVec3};
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::kernel::{Runs, at, each_column};
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_noise::stack::ColumnBuffers;
#[cfg(feature = "fast")]
use mcrs_minecraft_noise::stack::PlaneScale;
use mcrs_minecraft_noise::stack::{NoiseStack, Octave};
use mcrs_minecraft_noise::strata::{ALL_AXES, AXIS_X, AXIS_Y, AXIS_Z, Axes};
use mcrs_minecraft_numeric::Divisor;

const SHIFT_B_VALUE_FACTOR: f32 = 4.0;

#[derive(Default)]
pub(crate) struct ShiftedBuffers {
    coords: [Vec<f64>; 3],
    column: ColumnBuffers,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SamplerId(usize);

impl SamplerId {
    #[must_use]
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Debug)]
pub struct NoiseFunctionParams {
    sampler: SamplerId,
    range: Interval,
    xz_scale: f64,
    y_scale: f64,
}

impl NoiseFunctionParams {
    pub fn new(sampler: SamplerId, range: Interval, xz_scale: f64, y_scale: f64) -> Self {
        Self {
            sampler,
            range,
            xz_scale,
            y_scale,
        }
    }

    pub fn sampler(&self) -> SamplerId {
        self.sampler
    }

    pub fn xz_scale(&self) -> f64 {
        self.xz_scale
    }

    pub fn y_scale(&self) -> f64 {
        self.y_scale
    }

    #[inline]
    pub(crate) fn range(&self) -> Interval {
        self.range
    }

    pub(crate) fn axes(&self) -> Axes {
        let mut axes = ALL_AXES;
        if self.y_scale == 0.0 {
            axes &= !AXIS_Y;
        }
        if self.xz_scale == 0.0 {
            axes &= !(AXIS_X | AXIS_Z);
        }
        axes
    }

    pub fn shift_b(sampler: SamplerId, range: Interval) -> Self {
        Self::new(sampler, range, 0.25, 0.25)
    }

    pub(crate) fn eval_plain(
        &self,
        noise: &NoiseStack<Octave>,
        out: &mut [f32],
        ext: &SampleGrid,
        buffers: &mut ShiftedBuffers,
    ) {
        out.fill(0.0);
        #[cfg(feature = "fast")]
        if ext.size().y == 1 {
            let scale = PlaneScale {
                xz_scale: self.xz_scale,
                y_scale: self.y_scale,
                amplitude: 1.0,
            };
            noise.add_to_plane(out, ext, scale, &mut buffers.coords);
            return;
        }
        #[cfg(not(feature = "fast"))]
        let _ = buffers;
        noise.add_to_volume(out, ext, self.xz_scale, self.y_scale, 1.0);
    }

    pub(crate) fn eval_shift_b(
        &self,
        noise: &NoiseStack<Octave>,
        out: &mut [f32],
        ext: &SampleGrid,
    ) {
        let (size, min, step) = (ext.size(), ext.min_block(), ext.step());
        debug_assert_eq!(size.y, 1, "shift_b does not vary along Y");
        let transposed = SampleGrid::new(
            UVec3::new(size.z as u32, size.x as u32, 1),
            IVec3::new(min.z, min.x, 0),
            GridStep {
                x: step.z,
                y: step.x,
                z: Divisor::ONE,
            },
        );
        out.fill(0.0);
        noise.add_to_volume(
            out,
            &transposed,
            self.xz_scale,
            self.y_scale,
            SHIFT_B_VALUE_FACTOR,
        );
    }

    pub(crate) fn eval_shifted(
        &self,
        noise: &NoiseStack<Octave>,
        out: &mut [f32],
        [xs, ys, zs]: [Runs<'_>; 3],
        ext: &SampleGrid,
        buffers: &mut ShiftedBuffers,
    ) {
        let ShiftedBuffers { coords, column } = buffers;
        if ext.size().y == 1 {
            self.eval_shifted_plane(noise, out, [xs, ys, zs], ext, coords);
            return;
        }
        let [scaled_ys, _, _] = coords;
        each_column(out, ext, |run, ix, iz| {
            let (xs, ys, zs) = (xs.col(ix, iz), ys.col(ix, iz), zs.col(ix, iz));
            let base_x = f64::from(ext.block_x(ix as i32)) * self.xz_scale;
            let base_z = f64::from(ext.block_z(iz as i32)) * self.xz_scale;
            let block_y = |i: usize| f64::from(ext.block_y(i as i32)) * self.y_scale;
            if xs.len() > 1 || zs.len() > 1 {
                for (i, slot) in run.iter_mut().enumerate() {
                    *slot = noise.get(
                        base_x + f64::from(at(xs, i)),
                        block_y(i) + f64::from(at(ys, i)),
                        base_z + f64::from(at(zs, i)),
                    );
                }
                return;
            }
            let x = base_x + f64::from(at(xs, 0));
            let z = base_z + f64::from(at(zs, 0));
            scaled_ys.clear();
            scaled_ys.extend((0..run.len()).map(|i| block_y(i) + f64::from(at(ys, i))));
            noise.fill_column(run, x, z, scaled_ys, column);
        });
    }

    fn eval_shifted_plane(
        &self,
        noise: &NoiseStack<Octave>,
        out: &mut [f32],
        [xs, ys, zs]: [Runs<'_>; 3],
        ext: &SampleGrid,
        [x_coords, y_coords, z_coords]: &mut [Vec<f64>; 3],
    ) {
        let xz_scale = self.xz_scale;
        push_axis(x_coords, ext, xs, |ix, _| {
            f64::from(ext.block_x(ix)) * xz_scale
        });
        push_axis(y_coords, ext, ys, |_, _| {
            f64::from(ext.block_y(0)) * self.y_scale
        });
        push_axis(z_coords, ext, zs, |_, iz| {
            f64::from(ext.block_z(iz)) * xz_scale
        });
        noise.fill_points(out, x_coords, y_coords, z_coords);
    }
}

fn push_axis(
    coords: &mut Vec<f64>,
    ext: &SampleGrid,
    shift: Runs<'_>,
    block: impl Fn(i32, i32) -> f64,
) {
    coords.clear();
    let size = ext.size();
    for iz in 0..size.z {
        for ix in 0..size.x {
            let shift = at(shift.col(ix as usize, iz as usize), 0);
            coords.push(block(ix, iz) + f64::from(shift));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_noise::sample_grid::GridStep;
    use mcrs_minecraft_noise::strata::{AXIS_X, AXIS_Y, AXIS_Z, NO_AXES};
    use mcrs_minecraft_random::{RandomAlgorithm, RandomSource};

    fn sampler(seed: u64, first_octave: i32, amplitudes: &[f64]) -> NoiseStack<Octave> {
        mcrs_minecraft_noise::normal::create_parity(
            first_octave,
            amplitudes,
            &mut RandomSource::new(seed, RandomAlgorithm::Modern),
        )
    }

    fn noise(seed: u64) -> NoiseStack<Octave> {
        sampler(seed, -6, &[1.0, 1.0, 1.0])
    }

    fn column(bx: i32, bz: i32, min_y: i32, step_y: i32, sy: usize) -> SampleGrid {
        SampleGrid::new(
            UVec3::new(1, sy as u32, 1),
            IVec3::new(bx, min_y, bz),
            GridStep::of(IVec3::new(1, step_y, 1)).unwrap(),
        )
    }

    fn shifted(
        n: &NoiseStack<Octave>,
        p: &NoiseFunctionParams,
        ext: &SampleGrid,
        xs: &[f32],
        ys: &[f32],
        zs: &[f32],
    ) -> Vec<f32> {
        let axes = |run: &[f32]| if run.len() == 1 { NO_AXES } else { AXIS_Y };
        let mut out = vec![0.0f32; ext.point_count()];
        p.eval_shifted(
            n,
            &mut out,
            [
                Runs::new(xs, axes(xs), ext),
                Runs::new(ys, axes(ys), ext),
                Runs::new(zs, axes(zs), ext),
            ],
            ext,
            &mut ShiftedBuffers::default(),
        );
        out
    }

    #[test]
    fn a_scalar_run_agrees_with_the_head_of_the_full_run() {
        let n = noise(7);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.25, 0.125);
        let c = column(-9, 13, -8, 2, 5);
        let head = column(-9, 13, -8, 2, 1);

        let mut run = [0.0f32; 5];
        p.eval_plain(&n, &mut run, &c, &mut ShiftedBuffers::default());
        let mut first = [0.0f32; 1];
        p.eval_plain(&n, &mut first, &head, &mut ShiftedBuffers::default());
        assert_eq!(first[0].to_bits(), run[0].to_bits());

        let shifted_run = shifted(&n, &p, &c, &[0.3], &[-0.2], &[0.7]);
        let shifted_head = shifted(&n, &p, &head, &[0.3], &[-0.2], &[0.7]);
        assert_eq!(shifted_head[0].to_bits(), shifted_run[0].to_bits());
    }

    #[test]
    fn a_whole_extent_batch_agrees_with_the_columns_it_covers() {
        let n = noise(23);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.37, 0.11);
        let ext = SampleGrid::new(
            UVec3::new(3, 5, 2),
            IVec3::new(-9, -8, 13),
            GridStep::of(IVec3::new(2, 4, 3)).unwrap(),
        );
        let mut box_out = vec![0.0f32; ext.point_count()];
        p.eval_plain(&n, &mut box_out, &ext, &mut ShiftedBuffers::default());

        for iz in 0..2 {
            for ix in 0..3 {
                let c = column(ext.block_x(ix), ext.block_z(iz), -8, 4, 5);
                let mut run = [0.0f32; 5];
                p.eval_plain(&n, &mut run, &c, &mut ShiftedBuffers::default());
                let base = ext.index_unchecked(ix, 0, iz);
                for (i, value) in run.iter().enumerate() {
                    assert_eq!(
                        box_out[base + i].to_bits(),
                        value.to_bits(),
                        "{ix},{i},{iz}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_hoisted_column_is_bit_exact_against_point_by_point_get() {
        let n = noise(11);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.25, 0.125);
        let c = column(-9, 13, -8, 2, 5);
        let (sx, sy, sz) = (0.3f32, -0.2f32, 0.7f32);

        let out = shifted(&n, &p, &c, &[sx], &[sy], &[sz]);
        for (i, value) in out.iter().enumerate() {
            let expected = n.get(
                -9.0 * 0.25 + f64::from(sx),
                f64::from(c.block_y(i as i32)) * 0.125 + f64::from(sy),
                13.0 * 0.25 + f64::from(sz),
            );
            assert_eq!(value.to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn a_plane_with_shifts_that_vary_over_x_and_z_agrees_with_point_by_point_get() {
        let n = noise(19);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.25, 0.0);
        let ext = SampleGrid::new(
            UVec3::new(4, 1, 3),
            IVec3::new(-36, 64, 120),
            GridStep::of(IVec3::splat(4)).unwrap(),
        );
        let shift = |k: usize| (k as f32 * 0.37).sin() * 3.0;
        let xs: Vec<f32> = (0..ext.point_count()).map(shift).collect();
        let zs: Vec<f32> = (0..ext.point_count()).map(|k| shift(k + 11)).collect();
        let plane = AXIS_X | AXIS_Z;
        let mut out = vec![0.0f32; ext.point_count()];
        p.eval_shifted(
            &n,
            &mut out,
            [
                Runs::new(&xs, plane, &ext),
                Runs::new(&[0.5], NO_AXES, &ext),
                Runs::new(&zs, plane, &ext),
            ],
            &ext,
            &mut ShiftedBuffers::default(),
        );
        for iz in 0..3 {
            for ix in 0..4 {
                let k = (iz * 4 + ix) as usize;
                let expected = n.get(
                    f64::from(ext.block_x(ix)) * 0.25 + f64::from(xs[k]),
                    0.5,
                    f64::from(ext.block_z(iz)) * 0.25 + f64::from(zs[k]),
                );
                assert_eq!(out[k].to_bits(), expected.to_bits(), "{ix},{iz}");
            }
        }
    }

    #[test]
    fn a_shift_that_varies_along_y_falls_back_to_the_point_path() {
        let n = noise(11);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.25, 0.125);
        let c = column(4, -6, 0, 1, 3);
        let xs = [0.1f32, 0.9, -0.4];
        let zs = [0.5f32, -0.5, 0.25];

        let out = shifted(&n, &p, &c, &xs, &[0.0], &zs);
        for (i, value) in out.iter().enumerate() {
            let expected = n.get(
                4.0 * 0.25 + f64::from(xs[i]),
                f64::from(c.block_y(i as i32)) * 0.125,
                -6.0 * 0.25 + f64::from(zs[i]),
            );
            assert_eq!(value.to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn a_power_of_two_scale_makes_the_two_coordinate_associations_coincide() {
        let n = noise(5);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.25, 0.125);
        for bx in -40..40 {
            let c = column(bx, 3, -2, 1, 4);
            let mut out = [0.0f32; 4];
            p.eval_plain(&n, &mut out, &c, &mut ShiftedBuffers::default());
            for (i, value) in out.iter().enumerate() {
                let scalar = n.get(
                    f64::from(bx) * 0.25,
                    f64::from(c.block_y(i as i32)) * 0.125,
                    3.0 * 0.25,
                );
                assert_eq!(value.to_bits(), scalar.to_bits());
            }
        }
    }

    #[cfg(not(feature = "fast"))]
    #[test]
    fn eval_plain_folds_the_scale_into_the_frequency() {
        let n = sampler(9, 0, &[1.0; 9]);
        let p = NoiseFunctionParams::new(SamplerId::default(), n.range(), 0.6, 0.0);
        let mut differing = 0;
        for bx in -10000..10000 {
            let mut out = [0.0f32; 1];
            p.eval_plain(
                &n,
                &mut out,
                &column(bx, 7333, 0, 1, 1),
                &mut ShiftedBuffers::default(),
            );
            let scalar = n.get(bx as f64 * 0.6, 0.0, 7333.0 * 0.6);
            differing += (out[0].to_bits() != scalar.to_bits()) as usize;
        }
        assert_eq!(differing, 1);
    }

    fn shift_b_at(
        n: &NoiseStack<Octave>,
        p: &NoiseFunctionParams,
        bx: i32,
        bz: i32,
        by: i32,
    ) -> f32 {
        let mut out = [0.0f32; 1];
        p.eval_shift_b(n, &mut out, &SampleGrid::point(IVec3::new(bx, by, bz)));
        out[0]
    }

    #[test]
    fn shift_b_transposes_x_and_z_and_ignores_y() {
        let n = noise(3);
        let p = NoiseFunctionParams::shift_b(SamplerId::default(), n.range());

        let low = shift_b_at(&n, &p, 5, -17, -60);
        assert_eq!(low.to_bits(), shift_b_at(&n, &p, 5, -17, 100).to_bits());
        assert_ne!(low, shift_b_at(&n, &p, -17, 5, 0));

        let point = n.get(-17.0 * 0.25, 5.0 * 0.25, 0.0) * SHIFT_B_VALUE_FACTOR;
        assert!((low - point).abs() < 1e-4, "{low} vs {point}");
    }

    #[test]
    fn a_shift_b_extent_lays_its_columns_out_x_fastest() {
        let n = noise(3);
        let p = NoiseFunctionParams::shift_b(SamplerId::default(), n.range());
        let ext = SampleGrid::new(
            UVec3::new(3, 1, 2),
            IVec3::new(11, -64, -4),
            GridStep::of(IVec3::new(4, 1, 4)).unwrap(),
        );
        let mut out = vec![0.0f32; 6];
        p.eval_shift_b(&n, &mut out, &ext);
        for iz in 0..2 {
            for ix in 0..3 {
                let want = shift_b_at(&n, &p, 11 + 4 * ix, -4 + 4 * iz, -64);
                assert_eq!(out[(ix + iz * 3) as usize].to_bits(), want.to_bits());
            }
        }
    }
}

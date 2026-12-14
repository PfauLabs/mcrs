use crate::Noise;
use crate::gradient::{GradientNoise, wrap};
#[cfg(feature = "fast")]
use crate::gradient::{LANES, ScaledPoints};
use crate::interval::Interval;
#[cfg(feature = "fast")]
use crate::jmath::mul_add;
use crate::sample_grid::SampleGrid;
use mcrs_minecraft_random::Random;

#[derive(Debug, Clone, PartialEq)]
pub struct PerlinNoise(GradientNoise);

#[derive(Debug, Clone, PartialEq)]
pub struct SmearedPerlinNoise {
    base: GradientNoise,
    fudge_y_scale: f64,
}

impl PerlinNoise {
    pub fn from_random<T: Random>(random: &mut T) -> Self {
        Self(GradientNoise::from_random(random))
    }

    pub fn from_gradient(base: GradientNoise) -> Self {
        Self(base)
    }

    pub fn gradient(&self) -> &GradientNoise {
        &self.0
    }

    pub fn legacy_fill(
        &self,
        out: &mut [f32],
        offset: [f64; 3],
        size: [usize; 3],
        scale: [f64; 3],
        amplitude: f32,
    ) {
        self.0.legacy_fill(out, offset, size, scale, amplitude);
    }
}

impl Noise for PerlinNoise {
    fn range(&self) -> Interval {
        Interval::symmetric(2.0)
    }

    #[inline(always)]
    fn get(&self, x: f64, y: f64, z: f64) -> f32 {
        let mut out = [0.0f32; 1];
        self.0.column::<false>(x, z, &[y], 0.0, &mut out);
        out[0]
    }

    #[inline]
    fn get_column(&self, x: f64, z: f64, ys: &[f64], out: &mut [f32]) {
        debug_assert_eq!(ys.len(), out.len());
        self.0.column::<false>(x, z, ys, 0.0, out);
    }

    fn add_to_volume(
        &self,
        out: &mut [f32],
        volume: &SampleGrid,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        self.0
            .volume::<false>(out, volume, xz_scale, y_scale, 0.0, amplitude);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LegacyPerlin2dNoise(GradientNoise);

impl LegacyPerlin2dNoise {
    pub fn from_gradient(base: GradientNoise) -> Self {
        Self(base)
    }

    #[inline]
    pub(crate) fn get_xz(&self, x: f64, z: f64) -> f32 {
        let shifted_x = wrap(x) + self.0.offset_x;
        let shifted_z = wrap(z) + self.0.offset_z;
        let floor_x = shifted_x.floor();
        let floor_z = shifted_z.floor();
        self.0.sample_and_lerp(
            floor_x as i32,
            0,
            floor_z as i32,
            (shifted_x - floor_x) as f32,
            0.0,
            (shifted_z - floor_z) as f32,
            0.0,
        )
    }
}

impl Noise for LegacyPerlin2dNoise {
    fn range(&self) -> Interval {
        Interval::symmetric(2.0)
    }

    #[inline(always)]
    fn get(&self, x: f64, _y: f64, z: f64) -> f32 {
        self.get_xz(x, z)
    }

    #[inline]
    fn get_column(&self, x: f64, z: f64, ys: &[f64], out: &mut [f32]) {
        debug_assert_eq!(ys.len(), out.len());
        out.fill(self.get_xz(x, z));
    }

    fn add_to_volume(
        &self,
        out: &mut [f32],
        volume: &SampleGrid,
        xz_scale: f64,
        _y_scale: f64,
        amplitude: f32,
    ) {
        let size = volume.size();
        let mut slots = out.iter_mut();
        for iz in 0..size.z {
            let z = f64::from(volume.block_z(iz)) * xz_scale;
            for ix in 0..size.x {
                let value = amplitude * self.get_xz(f64::from(volume.block_x(ix)) * xz_scale, z);
                for slot in slots.by_ref().take(size.y as usize) {
                    *slot += value;
                }
            }
        }
    }
}

impl SmearedPerlinNoise {
    pub fn from_random<T: Random>(random: &mut T, fudge_y_scale: f64) -> Self {
        Self {
            base: GradientNoise::from_random(random),
            fudge_y_scale,
        }
    }

    pub fn from_gradient(base: GradientNoise, fudge_y_scale: f64) -> Self {
        Self {
            base,
            fudge_y_scale,
        }
    }

    pub fn gradient(&self) -> &GradientNoise {
        &self.base
    }

    pub fn fudge_y_scale(&self) -> f64 {
        self.fudge_y_scale
    }
}

impl Noise for SmearedPerlinNoise {
    fn range(&self) -> Interval {
        Interval::symmetric((self.fudge_y_scale.abs() + 2.0) as f32)
    }

    #[inline(always)]
    fn get(&self, x: f64, y: f64, z: f64) -> f32 {
        let mut out = [0.0f32; 1];
        self.get_column(x, z, &[y], &mut out);
        out[0]
    }

    #[inline]
    fn get_column(&self, x: f64, z: f64, ys: &[f64], out: &mut [f32]) {
        debug_assert_eq!(ys.len(), out.len());
        self.base.column::<true>(x, z, ys, self.fudge_y_scale, out);
    }

    fn add_to_volume(
        &self,
        out: &mut [f32],
        volume: &SampleGrid,
        xz_scale: f64,
        y_scale: f64,
        amplitude: f32,
    ) {
        self.base.volume::<true>(
            out,
            volume,
            xz_scale,
            y_scale,
            self.fudge_y_scale,
            amplitude,
        );
    }
}

#[cfg(feature = "fast")]
impl PerlinNoise {
    pub(crate) fn add_points(&self, out: &mut [f32], points: &ScaledPoints<'_>, amplitude: f32) {
        let (batched, rest) = out.as_chunks_mut::<LANES>();
        let whole = batched.len() * LANES;
        self.gradient()
            .add_lanes(batched.as_flattened_mut(), points, amplitude);
        let [scale_x, scale_y, scale_z] = points.scale;
        let coords = points.xs.iter().zip(points.ys).zip(points.zs).skip(whole);
        for (slot, ((&x, &y), &z)) in rest.iter_mut().zip(coords) {
            let sampled = self.get(x * scale_x, y * scale_y, z * scale_z);
            *slot = mul_add(amplitude, sampled, *slot);
        }
    }
}

#[cfg(test)]
mod modern {
    use crate::Noise;
    use crate::gradient::GradientNoise;
    use crate::perlin::{PerlinNoise, SmearedPerlinNoise};
    use mcrs_minecraft_random::legacy::LegacyRandom;

    #[test]
    fn modern_offset_is_vanilla() {
        use mcrs_minecraft_random::Random;
        let noise = GradientNoise::from_random(&mut LegacyRandom::new(845));
        let mut rng = LegacyRandom::new(845);
        let expected_x = rng.next_f64() * 256.0;
        let expected_y = rng.next_f64() * 256.0;
        let expected_z = rng.next_f64() * 256.0;
        assert_eq!(
            noise.offset_x, expected_x,
            "offset_x must equal vanilla next_f64()*256"
        );
        assert_eq!(
            noise.offset_y, expected_y,
            "offset_y must equal vanilla next_f64()*256"
        );
        assert_eq!(
            noise.offset_z, expected_z,
            "offset_z must equal vanilla next_f64()*256"
        );
    }

    fn assert_column_matches(
        plain: &PerlinNoise,
        smeared: &SmearedPerlinNoise,
        fudge: f64,
        x: f64,
        z: f64,
        ys: &[f64],
    ) {
        let mut column = vec![0.0f32; ys.len()];
        if fudge == 0.0 {
            plain.get_column(x, z, ys, &mut column);
        } else {
            smeared.get_column(x, z, ys, &mut column);
        }
        for (j, &y) in ys.iter().enumerate() {
            let mut one = [0.0f32; 1];
            if fudge == 0.0 {
                one[0] = plain.get(x, y, z);
            } else {
                smeared.get_column(x, z, &[y], &mut one);
            }
            assert_eq!(
                column[j].to_bits(),
                one[0].to_bits(),
                "column hoist diverged at x={x} z={z} y={y} fudge={fudge}"
            );
        }
    }

    #[test]
    fn column_matches_per_position_bit_for_bit() {
        let lattice = GradientNoise::from_random(&mut LegacyRandom::new(845));
        let plain = PerlinNoise::from_gradient(lattice.clone());
        for (y_step, fudge) in [(0.03_f64, 0.0_f64), (0.03, 0.25), (0.37, 2.0), (1.5, 0.0)] {
            let smeared = SmearedPerlinNoise::from_gradient(lattice.clone(), fudge);
            let ys: Vec<f64> = (0..49).map(|k| -64.0 + f64::from(k) * y_step).collect();
            for xi in 0..7 {
                for zi in 0..7 {
                    let x = -12.5 + f64::from(xi) * 3.7;
                    let z = 7.25 + f64::from(zi) * 5.3;
                    assert_column_matches(&plain, &smeared, fudge, x, z, &ys);
                }
            }
        }
    }
}

#[cfg(all(test, feature = "fast"))]
mod point_batch {
    use crate::normal::create_parity;
    use crate::sample_grid::GridStep;
    use crate::sample_grid::SampleGrid;
    use crate::stack::PlaneScale;
    use glam::IVec3;
    use mcrs_minecraft_random::{RandomAlgorithm, RandomSource};

    #[test]
    fn a_batch_of_points_samples_each_point_as_get_does() {
        let stack = create_parity(
            -7,
            &[1.0, 1.0, 2.0, 0.0, 1.0],
            &mut RandomSource::new(845, RandomAlgorithm::Modern),
        );
        let far = f64::from(1 << 25);
        let mut xs = vec![
            0.0,
            -1.0,
            3.25,
            -17.5,
            far + 0.75,
            -far - 0.25,
            1.0e9,
            -3.0e8,
        ];
        let mut zs = vec![2.0, -0.5, -far, far * 3.0, 12.0, -12.125, 4.0e7, 0.0];
        for k in 0..13 {
            let step = f64::from(k);
            xs.push(step * 37.7 - 200.0);
            zs.push(step * -11.3 + 64.0);
        }
        let ys: Vec<f64> = (0..xs.len()).map(|k| [0.0, -4.5, 7.0][k % 3]).collect();
        for count in [1, 8, xs.len()] {
            let mut out = vec![f32::NAN; count];
            stack.fill_points(&mut out, &xs[..count], &ys[..count], &zs[..count]);
            for (k, value) in out.iter().enumerate() {
                let expected = stack.get(xs[k], ys[k], zs[k]);
                assert_eq!(value.to_bits(), expected.to_bits(), "point {k} of {count}");
            }
        }
    }

    #[test]
    fn a_plane_adds_each_layer_as_the_volume_path_does() {
        let stack = create_parity(
            -9,
            &[1.0, 0.5, 1.0, 1.0],
            &mut RandomSource::new(42, RandomAlgorithm::Modern),
        );
        let planes = [
            SampleGrid::new(
                IVec3::new(5, 1, 3),
                IVec3::new(-37, 9, 1_204),
                GridStep::of(IVec3::new(4, 1, 4)).unwrap(),
            ),
            SampleGrid::new(
                IVec3::ONE,
                IVec3::new(1 << 26, -64, -(1 << 25)),
                GridStep::ONE,
            ),
            SampleGrid::new(
                IVec3::new(9, 1, 2),
                IVec3::new(30_000_000, 0, -7),
                GridStep::of(IVec3::new(16, 1, 16)).unwrap(),
            ),
        ];
        let scale = PlaneScale {
            xz_scale: 0.37,
            y_scale: 0.11,
            amplitude: 1.5,
        };
        let mut coords = Default::default();
        for plane in &planes {
            let mut batched = vec![0.25f32; plane.len()];
            stack.add_to_plane(&mut batched, plane, scale, &mut coords);
            let mut volume = vec![0.25f32; plane.len()];
            stack.add_to_volume(
                &mut volume,
                plane,
                scale.xz_scale,
                scale.y_scale,
                scale.amplitude,
            );
            let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&batched), bits(&volume), "{:?}", plane.min_block());
        }
    }
}

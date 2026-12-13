use crate::density_function::{DensityFunctionHolder, ProtoSpline, SplinePoint};

pub struct SplinePoints {
    coordinate: DensityFunctionHolder,
    points: Vec<SplinePoint>,
}

impl SplinePoints {
    pub fn new(coordinate: &DensityFunctionHolder) -> Self {
        Self {
            coordinate: coordinate.clone(),
            points: Vec::new(),
        }
    }

    fn push(mut self, location: f32, value: ProtoSpline, derivative: f32) -> Self {
        assert!(
            self.points
                .last()
                .is_none_or(|last| location > last.location),
            "spline points are added in ascending order"
        );
        self.points.push(SplinePoint {
            location,
            value,
            derivative,
        });
        self
    }

    pub fn value(self, location: f32, value: f32) -> Self {
        self.sloped(location, value, 0.0)
    }

    pub fn sloped(self, location: f32, value: f32, derivative: f32) -> Self {
        self.push(location, ProtoSpline::Constant(value), derivative)
    }

    pub fn spline(self, location: f32, spline: &ProtoSpline) -> Self {
        self.push(location, spline.clone(), 0.0)
    }

    pub fn build(self) -> ProtoSpline {
        assert!(!self.points.is_empty(), "a spline has at least one point");
        ProtoSpline::Multipoint {
            coordinate: self.coordinate,
            points: self.points.into(),
        }
    }
}

use core::fmt;

use crate::density_function::{DensityFunctionHolder, ProtoSpline, SplinePoint};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplineError {
    Empty,
    Unordered { location: f32 },
}

impl fmt::Display for SplineError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SplineError::Empty => f.write_str("a spline has at least one point"),
            SplineError::Unordered { location } => {
                write!(f, "spline point at {location} is not in ascending order")
            }
        }
    }
}

impl core::error::Error for SplineError {}

pub struct SplinePoints {
    coordinate: DensityFunctionHolder,
    points: Vec<SplinePoint>,
    error: Option<SplineError>,
}

impl SplinePoints {
    pub fn new(coordinate: &DensityFunctionHolder) -> Self {
        Self {
            coordinate: coordinate.clone(),
            points: Vec::new(),
            error: None,
        }
    }

    fn push(mut self, location: f32, value: ProtoSpline, derivative: f32) -> Self {
        if self.error.is_none()
            && self.points.last().is_some_and(|last| {
                location
                    .partial_cmp(&last.location)
                    .is_none_or(core::cmp::Ordering::is_le)
            })
        {
            self.error = Some(SplineError::Unordered { location });
        }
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

    pub fn build(self) -> Result<ProtoSpline, SplineError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if self.points.is_empty() {
            return Err(SplineError::Empty);
        }
        Ok(ProtoSpline::Multipoint {
            coordinate: self.coordinate,
            points: self.points.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::density_function::Df;

    #[test]
    fn a_bad_point_list_is_refused() {
        let points = || SplinePoints::new(&Df::from(0.5));
        let cases = [
            (points(), SplineError::Empty),
            (
                points().value(0.0, 1.0).value(0.0, 2.0),
                SplineError::Unordered { location: 0.0 },
            ),
            (
                points()
                    .value(1.0, 1.0)
                    .value(2.0, 2.0)
                    .value(0.5, 3.0)
                    .value(0.2, 4.0),
                SplineError::Unordered { location: 0.5 },
            ),
        ];
        for (builder, expected) in cases {
            assert_eq!(builder.build().err(), Some(expected));
        }
    }
}

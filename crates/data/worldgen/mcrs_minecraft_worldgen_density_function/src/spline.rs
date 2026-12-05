use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

#[derive(Clone, Debug)]
pub enum ProtoSpline<F> {
    Constant(f32),
    Multipoint(Box<ProtoMultipoint<F>>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    try_from = "PointsForm<F>",
    into = "PointsForm<F>",
    bound(
        serialize = "F: Serialize + Clone",
        deserialize = "F: Deserialize<'de>"
    )
)]
pub struct ProtoMultipoint<F> {
    pub coordinate: F,
    pub locations: Box<[f32]>,
    pub values: Box<[ProtoSpline<F>]>,
    pub derivatives: Box<[f32]>,
}

impl<F> ProtoSpline<F> {
    pub fn visit_coordinates(&self, f: &mut impl FnMut(&F)) {
        if let ProtoSpline::Multipoint(m) = self {
            f(&m.coordinate);
            for value in &m.values {
                value.visit_coordinates(f);
            }
        }
    }
}

impl<F> ProtoSpline<F> {
    pub fn points(coordinate: &F) -> SplinePoints<F>
    where
        F: Clone,
    {
        SplinePoints {
            coordinate: coordinate.clone(),
            locations: Vec::new(),
            values: Vec::new(),
            derivatives: Vec::new(),
        }
    }

    pub fn map_values(self, f: impl Fn(f32) -> f32 + Copy) -> Self {
        match self {
            ProtoSpline::Constant(value) => ProtoSpline::Constant(f(value)),
            ProtoSpline::Multipoint(mut multipoint) => {
                multipoint.values = multipoint
                    .values
                    .into_vec()
                    .into_iter()
                    .map(|value| value.map_values(f))
                    .collect();
                ProtoSpline::Multipoint(multipoint)
            }
        }
    }
}

pub struct SplinePoints<F> {
    coordinate: F,
    locations: Vec<f32>,
    values: Vec<ProtoSpline<F>>,
    derivatives: Vec<f32>,
}

impl<F: Clone> SplinePoints<F> {
    fn push(mut self, location: f32, value: ProtoSpline<F>, derivative: f32) -> Self {
        assert!(
            self.locations.last().is_none_or(|last| location > *last),
            "spline points are added in ascending order"
        );
        self.locations.push(location);
        self.values.push(value);
        self.derivatives.push(derivative);
        self
    }

    pub fn value(self, location: f32, value: f32) -> Self {
        self.sloped(location, value, 0.0)
    }

    pub fn sloped(self, location: f32, value: f32, derivative: f32) -> Self {
        self.push(location, ProtoSpline::Constant(value), derivative)
    }

    pub fn spline(self, location: f32, spline: &ProtoSpline<F>) -> Self {
        self.push(location, spline.clone(), 0.0)
    }

    pub fn build(self) -> ProtoSpline<F> {
        assert!(
            !self.locations.is_empty(),
            "a spline has at least one point"
        );
        ProtoSpline::Multipoint(Box::new(ProtoMultipoint {
            coordinate: self.coordinate,
            locations: self.locations.into(),
            values: self.values.into(),
            derivatives: self.derivatives.into(),
        }))
    }
}

impl<F: PartialEq> PartialEq for ProtoSpline<F> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Constant(a), Self::Constant(b)) => a.to_bits() == b.to_bits(),
            (Self::Multipoint(a), Self::Multipoint(b)) => a == b,
            _ => false,
        }
    }
}

impl<F: Eq> Eq for ProtoSpline<F> {}

impl<F: Hash> Hash for ProtoSpline<F> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Constant(v) => {
                0u8.hash(state);
                v.to_bits().hash(state);
            }
            Self::Multipoint(m) => {
                1u8.hash(state);
                m.hash(state);
            }
        }
    }
}

impl<F: PartialEq> PartialEq for ProtoMultipoint<F> {
    fn eq(&self, other: &Self) -> bool {
        self.coordinate == other.coordinate
            && self.values == other.values
            && bits(&self.locations) == bits(&other.locations)
            && bits(&self.derivatives) == bits(&other.derivatives)
    }
}

impl<F: Eq> Eq for ProtoMultipoint<F> {}

impl<F: Hash> Hash for ProtoMultipoint<F> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.coordinate.hash(state);
        bits(&self.locations).hash(state);
        self.values.hash(state);
        bits(&self.derivatives).hash(state);
    }
}

fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|v| v.to_bits()).collect()
}

impl<F: Serialize + Clone> Serialize for ProtoSpline<F> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            ProtoSpline::Constant(value) => serializer.serialize_f32(*value),
            ProtoSpline::Multipoint(multipoint) => multipoint.serialize(serializer),
        }
    }
}

impl<'de, F: Deserialize<'de>> Deserialize<'de> for ProtoSpline<F> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SplineVisitor<F>(PhantomData<F>);

        impl<'de, F: Deserialize<'de>> Visitor<'de> for SplineVisitor<F> {
            type Value = ProtoSpline<F>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a float or a spline object")
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<ProtoSpline<F>, E> {
                Ok(ProtoSpline::Constant(value as f32))
            }

            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<ProtoSpline<F>, E> {
                Ok(ProtoSpline::Constant(value as f32))
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<ProtoSpline<F>, E> {
                Ok(ProtoSpline::Constant(value as f32))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ProtoSpline<F>, A::Error> {
                ProtoMultipoint::<F>::deserialize(MapAccessDeserializer::new(map))
                    .map(|m| ProtoSpline::Multipoint(Box::new(m)))
            }
        }

        deserializer.deserialize_any(SplineVisitor(PhantomData))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(
        serialize = "F: Serialize + Clone",
        deserialize = "F: Deserialize<'de>"
    )
)]
struct PointsForm<F> {
    coordinate: F,
    points: Vec<PointForm<F>>,
}

#[derive(Serialize, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(
        serialize = "F: Serialize + Clone",
        deserialize = "F: Deserialize<'de>"
    )
)]
struct PointForm<F> {
    location: f32,
    value: ProtoSpline<F>,
    derivative: f32,
}

impl<F> TryFrom<PointsForm<F>> for ProtoMultipoint<F> {
    type Error = String;

    fn try_from(raw: PointsForm<F>) -> Result<Self, Self::Error> {
        if raw.points.is_empty() {
            return Err("List must have contents".to_string());
        }
        let mut locations = Vec::with_capacity(raw.points.len());
        let mut values = Vec::with_capacity(raw.points.len());
        let mut derivatives = Vec::with_capacity(raw.points.len());
        for point in raw.points {
            locations.push(point.location);
            values.push(point.value);
            derivatives.push(point.derivative);
        }
        Ok(ProtoMultipoint {
            coordinate: raw.coordinate,
            locations: locations.into_boxed_slice(),
            values: values.into_boxed_slice(),
            derivatives: derivatives.into_boxed_slice(),
        })
    }
}

impl<F> From<ProtoMultipoint<F>> for PointsForm<F> {
    fn from(multipoint: ProtoMultipoint<F>) -> Self {
        let ProtoMultipoint {
            coordinate,
            locations,
            values,
            derivatives,
        } = multipoint;
        let points = values
            .into_vec()
            .into_iter()
            .zip(locations.iter().zip(derivatives.iter()))
            .map(|(value, (&location, &derivative))| PointForm {
                location,
                value,
                derivative,
            })
            .collect();
        PointsForm { coordinate, points }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::density_function::DensityFunctionHolder;

    type Spline = ProtoSpline<DensityFunctionHolder>;

    const NESTED: &str = r#"{"coordinate":0.5,"points":[{"location":-1.0,"value":2.0,"derivative":0.0},{"location":1.0,"value":{"coordinate":0.25,"points":[{"location":0.0,"value":3.0,"derivative":1.0}]},"derivative":0.0}]}"#;

    #[test]
    fn the_either_round_trips_both_shapes() {
        let bare: Spline = serde_json::from_str("1.5").unwrap();
        assert_eq!(serde_json::to_string(&bare).unwrap(), "1.5");

        let nested: Spline = serde_json::from_str(NESTED).unwrap();
        assert_eq!(serde_json::to_string(&nested).unwrap(), NESTED);
    }

    #[test]
    fn an_empty_point_list_is_a_load_error() {
        serde_json::from_str::<Spline>(r#"{"coordinate":0.0,"points":[]}"#).unwrap_err();
    }

    #[test]
    fn signed_zero_survives_structural_equality() {
        let positive: Spline = serde_json::from_str(
            r#"{"coordinate":0.0,"points":[{"location":0.0,"value":1.0,"derivative":0.0}]}"#,
        )
        .unwrap();
        let negative: Spline = serde_json::from_str(
            r#"{"coordinate":0.0,"points":[{"location":0.0,"value":1.0,"derivative":-0.0}]}"#,
        )
        .unwrap();
        assert_ne!(positive, negative);
    }

    #[test]
    fn coordinates_are_visited_pre_order() {
        let nested: Spline = serde_json::from_str(NESTED).unwrap();
        let mut seen = Vec::new();
        nested.visit_coordinates(&mut |c| seen.push(c.as_constant()));
        assert_eq!(seen, vec![Some(0.5), Some(0.25)]);
    }
}

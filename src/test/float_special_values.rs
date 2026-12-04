use crate as pco_pack;
use crate::{PcoPack, PcoSerde};
use std::io::Cursor;

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct FloatRow {
    value: f64,
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct F32Row {
    value: f32,
}

#[test]
fn f64_nan_roundtrip() {
    let data = vec![FloatRow { value: f64::NAN }, FloatRow { value: 1.0 }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();
    let result = FloatRow::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_nan());
    assert!(!result[1].value.is_nan());
}

#[test]
fn f32_nan_roundtrip() {
    let data = vec![F32Row { value: f32::NAN }, F32Row { value: 1.0 }];
    let bytes = F32Row::serialize(data.clone()).unwrap();
    let result = F32Row::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_nan());
    assert!(!result[1].value.is_nan());
}

#[test]
fn f64_multiple_nans_roundtrip() {
    let data = vec![FloatRow { value: f64::NAN }, FloatRow { value: f64::NAN }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();
    let result = FloatRow::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_nan());
    assert!(result[1].value.is_nan());
}

#[test]
fn f64_infinity_roundtrip() {
    let data = vec![FloatRow { value: f64::INFINITY }, FloatRow { value: 1.0 }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();
    let result = FloatRow::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_infinite() && result[0].value > 0.0);
    assert!(!result[1].value.is_infinite());
}

#[test]
fn f64_neg_infinity_roundtrip() {
    let data = vec![FloatRow { value: f64::NEG_INFINITY }, FloatRow { value: 1.0 }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();
    let result = FloatRow::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_infinite() && result[0].value < 0.0);
    assert!(!result[1].value.is_infinite());
}

#[test]
fn f32_infinity_roundtrip() {
    let data = vec![F32Row { value: f32::INFINITY }, F32Row { value: 1.0 }];
    let bytes = F32Row::serialize(data.clone()).unwrap();
    let result = F32Row::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_infinite() && result[0].value > 0.0);
    assert!(!result[1].value.is_infinite());
}

#[test]
fn f32_neg_infinity_roundtrip() {
    let data = vec![F32Row { value: f32::NEG_INFINITY }, F32Row { value: 1.0 }];
    let bytes = F32Row::serialize(data.clone()).unwrap();
    let result = F32Row::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 2);
    assert!(result[0].value.is_infinite() && result[0].value < 0.0);
    assert!(!result[1].value.is_infinite());
}

#[test]
fn f64_mixed_special_values_roundtrip() {
    let data = vec![
        FloatRow { value: f64::NAN },
        FloatRow { value: f64::INFINITY },
        FloatRow { value: f64::NEG_INFINITY },
        FloatRow { value: 0.0 },
        FloatRow { value: -1e308 },
    ];
    let bytes = FloatRow::serialize(data.clone()).unwrap();
    let result = FloatRow::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 5);
    assert!(result[0].value.is_nan());
    assert!(result[1].value == f64::INFINITY);
    assert!(result[2].value == f64::NEG_INFINITY);
    assert!(!(result[3].value.is_nan() || result[3].value.is_infinite()));
    assert!(!(result[4].value.is_nan() || result[4].value.is_infinite()));
}

#[test]
fn f64_filter_infinity_not_in_finite_range() {
    let data = vec![
        FloatRow { value: 1.0 },
        FloatRow { value: f64::INFINITY },
        FloatRow { value: -5.0 },
        FloatRow { value: f64::INFINITY },
    ];
    let bytes = FloatRow::serialize(data.clone()).unwrap();

    let result =
        FloatRow::filter_bytes(&bytes, serde_json::json!({"value": {"start": 1e308, "end": f64::MAX}}), &[]).unwrap();
    assert!(result.is_empty());
}

#[test]
fn f64_filter_neg_infinity_not_in_finite_range() {
    let data = vec![FloatRow { value: f64::NEG_INFINITY }, FloatRow { value: -1e308 }, FloatRow { value: 0.0 }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();

    let result =
        FloatRow::filter_bytes(&bytes, serde_json::json!({"value": {"start": f64::MIN, "end": -1e307}}), &[]).unwrap();
    assert_eq!(result.len(), 1);
    assert!(!result[0].value.is_infinite());
}

#[test]
fn f64_filter_nan_no_exact_match() {
    let data = vec![FloatRow { value: f64::NAN }, FloatRow { value: 1.0 }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();

    let result = FloatRow::filter_bytes(&bytes, serde_json::json!({"value": 1.0}), &[]).unwrap();
    assert_eq!(result.len(), 1);
    assert!(!result[0].value.is_nan());
}

#[test]
fn f64_filter_nan_not_in_range() {
    let data = vec![FloatRow { value: f64::NAN }, FloatRow { value: 50.0 }];
    let bytes = FloatRow::serialize(data.clone()).unwrap();

    let result =
        FloatRow::filter_bytes(&bytes, serde_json::json!({"value": {"start": 0.0, "end": 100.0}}), &[]).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].value, 50.0);
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct VecFloatRow {
    values: Vec<f64>,
}

#[test]
fn vec_f64_special_values_roundtrip() {
    let data = vec![
        VecFloatRow { values: vec![f64::NAN, 1.0, f64::INFINITY] },
        VecFloatRow { values: vec![] },
        VecFloatRow { values: vec![f64::NEG_INFINITY, -5.0] },
    ];
    let bytes = VecFloatRow::serialize(data.clone()).unwrap();
    let result = VecFloatRow::deserialize(&bytes).unwrap();

    assert_eq!(result.len(), 3);
    assert!(result[0].values[0].is_nan());
    assert!(result[0].values[2] == f64::INFINITY);
    assert!(result[2].values[0] == f64::NEG_INFINITY);
}

// The rounded i64 domain has no image for NaN or the infinities, and it
// saturates on magnitudes past i64::MAX / 10^N. Such columns now fall back
// to float storage rounded to the same decimals: specials survive exactly
// and the finite values are still rounded.
#[test]
fn float_round_non_finite_column_falls_back_to_rounded_floats() {
    let data = vec![3.14159, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    let bytes = f64::write(data, 2, chrono::Duration::zero()).unwrap();
    assert_eq!(bytes[crate::bounds::BOUNDS_PREFIX_LEN], crate::bounds::PCO_STREAM_MAGIC);

    let mut reader = f64::read(&mut Cursor::new(&bytes[..]), 2, chrono::Duration::zero()).unwrap();
    let out: Vec<f64> = (0..4).map(|i| f64::get(&mut reader, i).unwrap().unwrap()).collect();
    assert_eq!(out[0], 3.14);
    assert!(out[1].is_nan());
    assert_eq!(out[2], f64::INFINITY);
    assert_eq!(out[3], f64::NEG_INFINITY);
}

#[test]
fn float_round_huge_magnitude_falls_back_to_rounded_floats() {
    let data = vec![1e308, -1e308, 3.14159];
    let bytes = f64::write(data, 2, chrono::Duration::zero()).unwrap();
    assert_eq!(bytes[crate::bounds::BOUNDS_PREFIX_LEN], crate::bounds::PCO_STREAM_MAGIC);

    let mut reader = f64::read(&mut Cursor::new(&bytes[..]), 2, chrono::Duration::zero()).unwrap();
    assert_eq!(f64::get(&mut reader, 0).unwrap().unwrap(), 1e308);
    assert_eq!(f64::get(&mut reader, 1).unwrap().unwrap(), -1e308);
    assert_eq!(f64::get(&mut reader, 2).unwrap().unwrap(), 3.14);
}

#[test]
fn float_round_finite_column_keeps_rounded_encoding() {
    let bytes = f64::write(vec![3.14159, 2.71828], 2, chrono::Duration::zero()).unwrap();
    assert_eq!(bytes[crate::bounds::BOUNDS_PREFIX_LEN], crate::float_round::FLOAT_ROUND_MAGIC);

    let mut reader = f64::read(&mut Cursor::new(&bytes[..]), 2, chrono::Duration::zero()).unwrap();
    assert_eq!(f64::get(&mut reader, 0).unwrap().unwrap(), 3.14);
    assert_eq!(f64::get(&mut reader, 1).unwrap().unwrap(), 2.72);
}

// The scaled-i64 domain has no negative zero, so a rounded column decodes
// -0.0-inputs to +0.0 whatever encoding the chunk ended up in.
#[test]
fn rounded_floats_never_yield_negative_zero() {
    // Fallback chunks (NaN forces it) and rounded chunks alike.
    for data in [vec![-0.001, f64::NAN], vec![-0.0, f64::INFINITY], vec![-0.001]] {
        let bytes = f64::write(data.clone(), 2, chrono::Duration::zero()).unwrap();
        let mut reader = f64::read(&mut Cursor::new(&bytes[..]), 2, chrono::Duration::zero()).unwrap();
        let out = f64::get(&mut reader, 0).unwrap().unwrap();
        assert_eq!(out, 0.0, "{data:?}");
        assert!(out.is_sign_positive(), "{data:?} decoded to -0.0");
    }
    // Unrounded columns keep what they were given.
    let bytes = f64::write(vec![-0.0], 0, chrono::Duration::zero()).unwrap();
    let mut reader = f64::read(&mut Cursor::new(&bytes[..]), 0, chrono::Duration::zero()).unwrap();
    assert!(f64::get(&mut reader, 0).unwrap().unwrap().is_sign_negative());
}

#[test]
fn rounded_f32_never_yields_negative_zero() {
    let data = vec![-0.001_f32, f32::NAN];
    let bytes = f32::write(data, 2, chrono::Duration::zero()).unwrap();
    let mut reader = f32::read(&mut Cursor::new(&bytes[..]), 2, chrono::Duration::zero()).unwrap();
    let out = f32::get(&mut reader, 0).unwrap().unwrap();
    assert_eq!(out, 0.0);
    assert!(out.is_sign_positive());
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
#[pco_pack(float_round = 2)]
struct RoundedFloatRow {
    value: f64,
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
#[pco_pack(float_round = 2)]
struct RoundedF32Row {
    value: f32,
}

#[test]
fn rounded_struct_preserves_special_values() {
    let data = vec![
        RoundedFloatRow { value: 1.5 },
        RoundedFloatRow { value: f64::NAN },
        RoundedFloatRow { value: f64::INFINITY },
        RoundedFloatRow { value: f64::NEG_INFINITY },
    ];
    let bytes = RoundedFloatRow::serialize(data.clone()).unwrap();
    let result = RoundedFloatRow::deserialize(&bytes).unwrap();
    assert_eq!(result[0].value, 1.5);
    assert!(result[1].value.is_nan());
    assert_eq!(result[2].value, f64::INFINITY);
    assert_eq!(result[3].value, f64::NEG_INFINITY);
}

#[test]
fn rounded_f32_struct_preserves_nan() {
    let data = vec![RoundedF32Row { value: 1.5 }, RoundedF32Row { value: f32::NAN }];
    let bytes = RoundedF32Row::serialize(data.clone()).unwrap();
    let result = RoundedF32Row::deserialize(&bytes).unwrap();
    assert_eq!(result[0].value, 1.5);
    assert!(result[1].value.is_nan());
}

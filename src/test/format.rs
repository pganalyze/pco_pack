//! `format::column_bounds` must report exactly the prefix metadata the
//! crate's own skip checks (`metadata_excludes`) will act on, and refuse
//! prefixes a reader would not trust.
use crate::format::{self, BoundsKind};
use crate::{Filter, PcoSerde};

fn col<T: PcoSerde>(data: Vec<T>, float_round: u32) -> Vec<u8> {
    T::write(data, float_round, chrono::Duration::zero()).unwrap()
}

/// Hand-built prefix with the given raw bytes, for shapes no writer emits.
fn header(kind: u8, flags: u8, min: i64, max: i64, decimals: u8, body: u8) -> Vec<u8> {
    let mut buf = vec![0xFD, kind, flags];
    buf.extend_from_slice(&min.to_le_bytes());
    buf.extend_from_slice(&max.to_le_bytes());
    buf.push(decimals);
    buf.push(body);
    buf
}

const I64_OK: u8 = 3;
const F64_OK: u8 = 8;

#[test]
fn integer_prefixes_report_the_folded_range() {
    let b = format::column_bounds(&col(vec![1i64, 5, -2], 0)).unwrap();
    assert_eq!(b.kind(), BoundsKind::I64);
    assert_eq!(b.kind().name(), "i64");
    assert!(b.exact());
    assert!(!b.has_nan());
    assert_eq!(b.min_i64(), Some(-2));
    assert_eq!(b.max_i64(), Some(5));
    assert_eq!(b.min_f64(), None);
    assert_eq!(b.decimals(), 0);

    // `exact` drops to false only when a u64 column crosses i64::MAX, the
    // one case where skipping from the i64 projection is unsound.
    assert!(!format::column_bounds(&col(vec![0u64, u64::MAX], 0)).unwrap().exact());
    assert!(format::column_bounds(&col(vec![0u64, i64::MAX as u64], 0)).unwrap().exact());

    // Empty columns keep the inverted sentinel so readers never skip from it.
    let b = format::column_bounds(&col(Vec::<i64>::new(), 0)).unwrap();
    assert!(b.exact());
    assert!(b.min_i64().unwrap() > b.max_i64().unwrap());
}

#[test]
fn prefixes_follow_wrappers() {
    // Option and Vec hoist the inner column's header to the blob front.
    let b = format::column_bounds(&col(vec![Some(3i64), None, Some(7)], 0)).unwrap();
    assert_eq!(b.kind(), BoundsKind::I64);
    assert_eq!((b.min_i64(), b.max_i64()), (Some(3), Some(7)));

    let b = format::column_bounds(&col(vec![vec![1i64, 2], vec![]], 0)).unwrap();
    assert_eq!((b.min_i64(), b.max_i64()), (Some(1), Some(2)));

    // A wrapper over an inner type without bounds carries the sentinel header;
    // there is nothing to report.
    let none_header = header(0xFF, 0, 0, 0, 0, 0x70);
    assert!(format::column_bounds(&none_header).is_none());
}

#[test]
fn bounds_less_columns_report_nothing() {
    assert!(format::column_bounds(&col(vec![true, false], 0)).is_none());
    assert!(format::column_bounds(&col(vec!["a".to_string(), "b".into()], 0)).is_none());
    assert!(format::column_bounds(&col(vec![serde_json::json!({"k": 1})], 0)).is_none());
    assert!(format::column_bounds(&col(vec![uuid::Uuid::nil()], 0)).is_none());
}

#[test]
fn float_prefixes_flag_nan_without_bounding_it() {
    let plain = col(vec![1.0f64, 2.0], 0);
    let b = format::column_bounds(&plain).unwrap();
    assert_eq!(b.kind(), BoundsKind::F64);
    assert!(!b.has_nan());
    assert_eq!((b.min_f64(), b.max_f64()), (Some(1.0), Some(2.0)));
    assert!(b.exact());

    // NaN is dropped from the fold but marked. The range still bounds every
    // finite value, and IEEE comparisons against NaN fail, so skipping on the
    // finite range remains sound even with the bit set.
    let with_nan = col(vec![1.0f64, f64::NAN, 2.0], 0);
    let b = format::column_bounds(&with_nan).unwrap();
    assert!(b.has_nan());
    assert!(b.exact());
    assert_eq!((b.min_f64(), b.max_f64()), (Some(1.0), Some(2.0)));
    assert!(f64::metadata_excludes(&with_nan, &Filter::Range(5..=6)));

    // An all-NaN fold is empty; min > max and no reader skips from it.
    let only_nan = col(vec![f64::NAN; 3], 0);
    let b = format::column_bounds(&only_nan).unwrap();
    assert!(b.has_nan());
    assert!(b.min_f64().unwrap() > b.max_f64().unwrap());
    assert!(!f64::metadata_excludes(&only_nan, &Filter::Range(5..=6)));

    // Rounded columns containing non-finite values fall back to the float
    // domain (which has no marker body), so decimals return to 0.
    let rounded_nan = col(vec![1.5f64, f64::NAN], 2);
    let b = format::column_bounds(&rounded_nan).unwrap();
    assert_eq!(b.decimals(), 0);
    assert!(b.has_nan());

    // The narrower widths carry the same flag.
    assert!(format::column_bounds(&col(vec![0.5f32, f32::NAN], 0)).unwrap().has_nan());
    assert!(format::column_bounds(&col(vec![half::f16::from_f32(1.0), half::f16::NAN], 0)).unwrap().has_nan());
}

#[test]
fn rounded_floats_report_decimals() {
    let b = format::column_bounds(&col(vec![1.23456f64, 2.0], 2)).unwrap();
    assert_eq!(b.decimals(), 2);
    assert!(!b.has_nan());
    assert!(b.exact());
    // Folded range in the decoded (unrounded) domain.
    let (min, max) = (b.min_f64().unwrap(), b.max_f64().unwrap());
    assert!((min - 1.23).abs() < 1e-9 && (max - 2.0).abs() < 1e-9);
}

#[test]
fn untrustworthy_prefixes_report_nothing() {
    let ok = header(I64_OK, 1, 0, 10, 0, 0x70);
    assert_eq!(format::column_bounds(&ok).unwrap().max_i64(), Some(10));

    // No prefix at all.
    assert!(format::column_bounds(&[0u8; 21]).is_none());
    // Too short for the prefix, or a prefix with no body byte.
    assert!(format::column_bounds(&ok[..12]).is_none());
    assert!(format::column_bounds(&ok[..format::BOUNDS_PREFIX_LEN]).is_none());

    // Unknown kind byte, including the bounds-less wrapper sentinel.
    assert!(format::column_bounds(&header(0x0B, 1, 0, 10, 0, 0x70)).is_none());
    assert!(format::column_bounds(&header(0xFF, 1, 0, 10, 0, 0x70)).is_none());

    // Unknown flags bits, or the has_nan bit on an integer kind.
    assert!(format::column_bounds(&header(I64_OK, 0b100, 0, 10, 0, 0x70)).is_none());
    assert!(format::column_bounds(&header(I64_OK, 0b10, 0, 10, 0, 0x70)).is_none());

    // Body magics the kind never pairs with the prefix.
    assert!(format::column_bounds(&header(I64_OK, 1, 0, 10, 0, 0xFE)).is_none());
    assert!(format::column_bounds(&header(I64_OK, 1, 0, 10, 1, 0x70)).is_none());
    assert!(format::column_bounds(&header(F64_OK, 1, 0, 10, 0, 0x00)).is_none());

    // Decimals beyond the compile-time cap.
    assert!(format::column_bounds(&header(F64_OK, 1, 0, 10, 9, 0xFE)).is_none());
    // Decimals claim rounding but the body has no float_round marker.
    assert!(format::column_bounds(&header(F64_OK, 1, 0, 10, 2, 0x70)).is_none());
    // A float_round-marked body but zero decimals: one of the two lies.
    assert!(format::column_bounds(&header(F64_OK, 1, 0, 10, 0, 0xFE)).is_none());

    // A trusted flags byte with exact clear is reported, not refused: it just
    // tells the reader not to skip from the range.
    let inexact = header(I64_OK, 0, 0, 10, 0, 0x70);
    let b = format::column_bounds(&inexact).unwrap();
    assert!(!b.exact());
    assert!(!i64::metadata_excludes(&inexact, &Filter::Range(50..=60)));
}

#[test]
fn prefix_length_matches_writers() {
    assert_eq!(format::BOUNDS_PREFIX_LEN, 20);
    // The magic sits at byte 0 and decimals at byte 19 of every emitted prefix.
    let b = col(vec![1.0f64, 2.0], 0);
    assert_eq!(b[0], 0xFD);
    assert_eq!(b[19], 0);
}

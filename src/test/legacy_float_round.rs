//! pco_store wrote `float_round` columns before bounds headers and the
//! `FLOAT_ROUND_MAGIC` body marker existed: the column blob is a bare pco
//! stream of i64s scaled by `10^decimals`. Readers must restore the floats
//! from the caller-supplied rounding; that is the read argument's only
//! meaning, and it must not fire on any shape modern writers emit.
//!
//! Old pco_store generated `(v * 10^N).round() as i64` for bare non-Option
//! float fields (Option fields went through msgpack instead), so the
//! fallback is exactly the bare-column case.
use crate::{PcoSerde, half};
use anyhow::Context;
use chrono::Duration;
use std::io::Cursor;

/// Byte-for-byte what old pco_store stored: an unmarked pco stream of
/// scaled i64s. Mirrors the old multiplier (`10^N` via f32) so fixtures
/// match real data.
fn legacy_blob(values: &[f64], decimals: u32) -> Vec<u8> {
    let scale = 10i32.pow(decimals) as f32 as f64;
    let scaled: Vec<i64> = values.iter().map(|v| (v * scale).round() as i64).collect();
    pco::standalone::simple_compress(&scaled, &pco::ChunkConfig::default()).unwrap()
}

fn read_f64(blob: &[u8], float_round: u32) -> anyhow::Result<Vec<f64>> {
    let mut src = Cursor::new(blob);
    let mut reader = f64::read(&mut src, float_round, Duration::zero())?;
    let n = f64::reader_len(&mut reader)?;
    (0..n).map(|i| f64::get(&mut reader, i)?.context("row index within column length")).collect()
}

#[test]
fn legacy_scaled_floats_unscale_with_the_caller_rounding() {
    // Halves stay exact through f64, f32, and f16 arithmetic.
    let values = [123.25, -0.75, 8.0];
    let blob = legacy_blob(&values, 2);
    assert_eq!(read_f64(&blob, 2).unwrap().as_slice(), values);

    let mut src = Cursor::new(&blob[..]);
    let mut r32 = f32::read(&mut src, 2, Duration::zero()).unwrap();
    let got: Vec<f32> = (0..3).map(|i| f32::get(&mut r32, i).unwrap().unwrap()).collect();
    assert_eq!(got, vec![123.25f32, -0.75, 8.0]);

    let mut src = Cursor::new(&blob[..]);
    let mut r16 = half::f16::read(&mut src, 2, Duration::zero()).unwrap();
    let got: Vec<half::f16> = (0..3).map(|i| half::f16::get(&mut r16, i).unwrap().unwrap()).collect();
    assert_eq!(got, vec![half::f16::from_f32(123.25), half::f16::from_f32(-0.75), half::f16::from_f32(8.0)]);
}

#[test]
fn no_fallback_without_caller_rounding() {
    // Status quo for a caller that does not know the rounding: the old
    // coercion path surfaces the scaled integers.
    let blob = legacy_blob(&[123.25, -0.75, 8.0], 2);
    assert_eq!(read_f64(&blob, 0).unwrap().as_slice(), &[12325.0, -75.0, 800.0]);
}

#[test]
fn marked_bodies_still_win_over_the_argument() {
    // A modern rounded blob decodes through its own marker; a mismatching
    // caller rounding must not rescale it.
    let blob = f64::write(vec![1.5, 2.5], 2, Duration::zero()).unwrap();
    assert_eq!(read_f64(&blob, 5).unwrap().as_slice(), &[1.5, 2.5]);
}

#[test]
fn modern_integer_blobs_never_scale_as_floats() {
    // Schema evolution reads a modern i64 column as f64. The header rules
    // the legacy fallback out even when the caller passes decimals, so the
    // values come back unscaled.
    let blob = i64::write(vec![12345, 800], 0, Duration::zero()).unwrap();
    assert_eq!(read_f64(&blob, 2).unwrap().as_slice(), &[12345.0, 800.0]);
}

#[test]
fn modern_wrapped_integer_columns_never_scale_as_floats() {
    // Wrapper inner bodies are headerless at their own front (the wrapper
    // hoists the header to the blob front), but they never sit at position
    // zero, and the legacy gate only fires at the blob front. Reading a
    // modern Option<i64> or Vec<i64> column through the float type must
    // therefore keep the unscaled values.
    let blob = <Option<i64>>::write(vec![Some(12345), None, Some(800)], 0, Duration::zero()).unwrap();
    let mut src = Cursor::new(&blob[..]);
    let mut reader = <Option<f64>>::read(&mut src, 2, Duration::zero()).unwrap();
    let got: Vec<Option<f64>> = (0..3).map(|i| Option::<f64>::get(&mut reader, i).unwrap().unwrap()).collect();
    assert_eq!(got, vec![Some(12345.0), None, Some(800.0)]);

    let blob = <Vec<i64>>::write(vec![vec![12345, 7], vec![]], 0, Duration::zero()).unwrap();
    let mut src = Cursor::new(&blob[..]);
    let mut reader = <Vec<f64>>::read(&mut src, 2, Duration::zero()).unwrap();
    let got: Vec<Vec<f64>> = (0..2).map(|i| Vec::<f64>::get(&mut reader, i).unwrap().unwrap()).collect();
    assert_eq!(got, vec![vec![12345.0, 7.0], vec![]]);
}

#[test]
fn legacy_fallback_rejects_out_of_range_rounding() {
    let blob = legacy_blob(&[1.5], 2);
    let err = read_f64(&blob, crate::float_round::MAX_FLOAT_ROUND_PRECISION + 1).unwrap_err();
    assert!(err.to_string().contains("corrupt float_round decimals"), "{err}");
}

#[test]
fn foreign_bodies_keep_their_old_failure() {
    // Headerless bytes that are not a pco stream must not be "recovered"
    // by the fallback; the decompression error is the contract.
    let blob = vec![0x28u8, 0xB5, 0x2F, 0xFD, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    assert!(read_f64(&blob, 2).is_err());
}

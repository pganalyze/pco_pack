use crate as pco_pack;
use crate::{PcoPack, PcoSerde};

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct BoolRow {
    value: bool,
}

#[test]
fn bool_roundtrip() {
    let data: Vec<BoolRow> = vec![
        BoolRow { value: true },
        BoolRow { value: false },
        BoolRow { value: true },
        BoolRow { value: true },
        BoolRow { value: false },
    ];
    let bytes = BoolRow::serialize(data.clone()).unwrap();
    let result = BoolRow::deserialize(&bytes).unwrap();
    assert_eq!(data, result);
}

fn serialize_bool_pco_u16(data: Vec<bool>) -> Vec<u8> {
    let u8_data: Vec<u16> = data.into_iter().map(|b| if b { 1 } else { 0 }).collect();
    let config = pco::ChunkConfig::default().with_enable_8_bit(true);
    pco::standalone::simple_compress(&u8_data, &config).unwrap()
}

#[test]
fn bool_backward_compat_roundtrip() {
    let data: Vec<bool> = vec![true, false, true, true, false, false, true, false];
    let pco_buf = serialize_bool_pco_u16(data.clone());
    let mut cursor = std::io::Cursor::new(&pco_buf[..]);
    let mut de_columns = bool::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    let row_count = bool::reader_len(&mut de_columns).unwrap();
    assert_eq!(row_count, data.len());
    for (row_idx, &expected) in data.iter().enumerate() {
        let val = bool::get(&mut de_columns, row_idx).unwrap().unwrap();
        assert_eq!(val, expected);
    }
}

#[test]
fn bool_backward_compat_pop_values() {
    let data: Vec<bool> = vec![true, false, true, false, true];
    let pco_buf = serialize_bool_pco_u16(data.clone());
    let mut cursor = std::io::Cursor::new(&pco_buf[..]);
    let mut de_columns = bool::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    for (row_idx, &expected) in data.iter().enumerate() {
        let val = bool::get(&mut de_columns, row_idx).unwrap().unwrap();
        assert_eq!(val, expected);
    }
}

#[test]
fn filter_bool_true() {
    let data: Vec<BoolRow> = vec![
        BoolRow { value: true },
        BoolRow { value: false },
        BoolRow { value: true },
        BoolRow { value: true },
        BoolRow { value: false },
    ];
    let bytes = BoolRow::serialize(data).unwrap();
    let result = BoolRow::filter_bytes(&bytes, serde_json::json!({"value": true}), &[]).unwrap();
    assert_eq!(result.len(), 3);
    assert!(result.iter().all(|r| r.value));
}

#[test]
fn filter_bool_false() {
    let data: Vec<BoolRow> = vec![
        BoolRow { value: true },
        BoolRow { value: false },
        BoolRow { value: true },
        BoolRow { value: true },
        BoolRow { value: false },
    ];
    let bytes = BoolRow::serialize(data).unwrap();
    let result = BoolRow::filter_bytes(&bytes, serde_json::json!({"value": false}), &[]).unwrap();
    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|r| !r.value));
}

#[test]
fn filter_bool_only_false() {
    let data: Vec<BoolRow> = vec![BoolRow { value: false }, BoolRow { value: false }, BoolRow { value: false }];
    let bytes = BoolRow::serialize(data).unwrap();
    let result = BoolRow::filter_bytes(&bytes, serde_json::json!({"value": false}), &[]).unwrap();
    assert_eq!(result.len(), 3);
    let result = BoolRow::filter_bytes(&bytes, serde_json::json!({"value": true}), &[]).unwrap();
    assert_eq!(result.len(), 0);
}

#[test]
fn filter_bool_only_true() {
    let data: Vec<BoolRow> = vec![BoolRow { value: true }, BoolRow { value: true }, BoolRow { value: true }];
    let bytes = BoolRow::serialize(data).unwrap();
    let result = BoolRow::filter_bytes(&bytes, serde_json::json!({"value": true}), &[]).unwrap();
    assert_eq!(result.len(), 3);
    let result = BoolRow::filter_bytes(&bytes, serde_json::json!({"value": false}), &[]).unwrap();
    assert_eq!(result.len(), 0);
}

// Regression: read() used to consume to the buffer end, hiding every
// column stored after a bool.
#[test]
fn bool_read_consumes_only_its_frame() {
    let values = vec![true, false, true];
    let mut bytes = bool::write(values.clone(), 0, chrono::Duration::zero()).unwrap();
    let frame_len = bytes.len();
    bytes.extend_from_slice(&i64::write(vec![7i64, 8, 9], 0, chrono::Duration::zero()).unwrap());

    let mut cursor = std::io::Cursor::new(&bytes[..]);
    let mut reader = bool::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(cursor.position() as usize, frame_len);
    assert_eq!(bool::reader_len(&mut reader).unwrap(), values.len());
    for (i, &expected) in values.iter().enumerate() {
        assert_eq!(bool::get(&mut reader, i).unwrap().unwrap(), expected);
    }

    let mut nums = i64::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(i64::reader_len(&mut nums).unwrap(), 3);
    assert_eq!(i64::get(&mut nums, 2).unwrap().unwrap(), 9);
}

fn roundtrip_tuple2<T>(data: Vec<T>) -> Vec<T>
where
    T: PcoSerde,
    T::Reader: Clone + Default,
{
    let bytes = T::write(data.clone(), 0, chrono::Duration::zero()).unwrap();
    let mut cursor = std::io::Cursor::new(&bytes[..]);
    let mut reader = T::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(T::reader_len(&mut reader).unwrap(), data.len());
    let rows: Vec<T> = (0..data.len()).map(|i| T::get(&mut reader, i).unwrap().unwrap()).collect();
    assert_eq!(cursor.position() as usize, bytes.len(), "reader must stop at the buffer end");
    rows
}

#[test]
fn bool_first_in_tuple_roundtrip() {
    let data: Vec<(bool, i64)> = vec![(true, 1), (false, 2), (true, 3)];
    assert_eq!(roundtrip_tuple2(data.clone()), data);
}

#[test]
fn bool_last_in_tuple_roundtrip() {
    let data: Vec<(i64, bool)> = vec![(1, true), (2, false), (3, true)];
    assert_eq!(roundtrip_tuple2(data.clone()), data);
}

// True values in the second column expose the old bug where the first read
// swallowed both frames and the second column came back all false.
#[test]
fn bool_pair_in_tuple_keeps_both_columns() {
    let data: Vec<(bool, bool)> = vec![(false, true), (true, true)];
    assert_eq!(roundtrip_tuple2(data.clone()), data);
}

#[test]
fn option_bool_then_number_in_tuple_roundtrip() {
    let data: Vec<(Option<bool>, i64)> = vec![(Some(true), 1), (None, 2), (Some(false), 3)];
    assert_eq!(roundtrip_tuple2(data.clone()), data);
}

// Regression: the legacy pco path used to jump the cursor to the buffer end.
#[test]
fn legacy_pco_bool_advances_cursor_exactly() {
    let bools: Vec<bool> = vec![true, false, true];
    let mut bytes = serialize_bool_pco_u16(bools.clone());
    let bool_len = bytes.len();
    bytes.extend_from_slice(&i64::write(vec![7i64, 8, 9], 0, chrono::Duration::zero()).unwrap());

    let mut cursor = std::io::Cursor::new(&bytes[..]);
    let mut reader = bool::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(cursor.position() as usize, bool_len);
    for (i, &expected) in bools.iter().enumerate() {
        assert_eq!(bool::get(&mut reader, i).unwrap().unwrap(), expected);
    }

    let mut nums = i64::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(i64::reader_len(&mut nums).unwrap(), 3);
    assert_eq!(i64::get(&mut nums, 1).unwrap().unwrap(), 8);
}

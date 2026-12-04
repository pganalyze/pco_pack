use crate as pco_pack;
use crate::{PcoPack, PcoSerde};

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct UuidRecord {
    id: i64,
    thing_id: uuid::Uuid,
}

#[test]
fn uuid_filter_type_error_includes_field_and_type() {
    let data = vec![UuidRecord { id: 1, thing_id: uuid::Uuid::nil() }];
    let bytes = UuidRecord::serialize(data).unwrap();

    let result = UuidRecord::filter_bytes(&bytes, serde_json::json!({"thing_id": 42}), &[]);
    let err = result.unwrap_err().to_string();
    assert!(err.contains("Failed to resolve filter for field 'thing_id'"), "error message: {err}");
    assert!(err.contains("Expected string or array for UUID filter, got number"), "error message: {err}");
}

fn roundtrip(data: Vec<UuidRecord>) -> Vec<UuidRecord> {
    let bytes = UuidRecord::serialize(data).unwrap();
    UuidRecord::deserialize(&bytes).unwrap()
}

#[test]
fn uuid_roundtrip() {
    let uuid = uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap();
    let data = vec![UuidRecord { id: 1, thing_id: uuid }];
    assert_eq!(roundtrip(data.clone()), data);
}

#[test]
fn uuid_nil_roundtrip() {
    let uuid = uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap();
    let data = vec![UuidRecord { id: 1, thing_id: uuid }];
    assert_eq!(roundtrip(data.clone()), data);
}

#[test]
fn uuid_max_roundtrip() {
    let uuid = uuid::Uuid::parse_str("ffffffff-ffff-ffff-ffff-ffffffffffff").unwrap();
    let data = vec![UuidRecord { id: 1, thing_id: uuid }];
    assert_eq!(roundtrip(data.clone()), data);
}

#[test]
fn uuid_filter_string_match() {
    let target = uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap();
    let data = vec![
        UuidRecord { id: 1, thing_id: uuid::Uuid::nil() },
        UuidRecord { id: 2, thing_id: target },
        UuidRecord { id: 3, thing_id: uuid::Uuid::max() },
    ];
    let bytes = UuidRecord::serialize(data).unwrap();
    let query = serde_json::json!({"thing_id": "67e55044-10b1-426f-9247-bb680e5fe0c8"});
    let result = UuidRecord::filter_bytes(&bytes, query, &[]).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].thing_id, target);
}

#[test]
fn uuid_filter_string_mismatch() {
    let data = vec![
        UuidRecord { id: 1, thing_id: uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap() },
        UuidRecord { id: 2, thing_id: uuid::Uuid::max() },
    ];
    let bytes = UuidRecord::serialize(data).unwrap();
    let query = serde_json::json!({"thing_id": "00000000-0000-0000-0000-000000000000"});
    let result = UuidRecord::filter_bytes(&bytes, query, &[]).unwrap();
    assert!(result.is_empty());
}

#[test]
fn uuid_filter_inclusion_match() {
    let target = uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap();
    let data = vec![
        UuidRecord { id: 1, thing_id: uuid::Uuid::nil() },
        UuidRecord { id: 2, thing_id: target },
        UuidRecord { id: 3, thing_id: uuid::Uuid::max() },
    ];
    let bytes = UuidRecord::serialize(data).unwrap();
    let query = serde_json::json!({
        "thing_id": ["00000000-0000-0000-0000-000000000000", "67e55044-10b1-426f-9247-bb680e5fe0c8"]
    });
    let result = UuidRecord::filter_bytes(&bytes, query, &[]).unwrap();
    assert_eq!(result.len(), 2);
}

#[test]
fn uuid_filter_inclusion_not_found() {
    let data = vec![
        UuidRecord { id: 1, thing_id: uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap() },
        UuidRecord { id: 2, thing_id: uuid::Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap() },
    ];
    let bytes = UuidRecord::serialize(data).unwrap();
    let query = serde_json::json!({
        "thing_id": ["00000000-0000-0000-0000-000000000000", "ffffffff-ffff-ffff-ffff-ffffffffffff"]
    });
    let result = UuidRecord::filter_bytes(&bytes, query, &[]).unwrap();
    assert!(result.is_empty());
}

#[test]
fn uuid_filter_invalid_uuid() {
    let data = vec![UuidRecord { id: 1, thing_id: uuid::Uuid::nil() }];
    let bytes = UuidRecord::serialize(data).unwrap();
    let query = serde_json::json!({"thing_id": "not-a-uuid"});
    let result = UuidRecord::filter_bytes(&bytes, query, &[]);
    assert!(result.is_err());
}

#[test]
fn uuid_filter_nested_field_error() {
    let data = vec![UuidRecord { id: 1, thing_id: uuid::Uuid::nil() }];
    let bytes = UuidRecord::serialize(data).unwrap();
    let query = serde_json::json!({"thing_id.nested": "67e55044-10b1-426f-9247-bb680e5fe0c8"});
    let result = UuidRecord::filter_bytes(&bytes, query, &[]);
    assert!(result.is_err());
}

// Regression: read() used to consume to the buffer end, hiding every
// column stored after a uuid.
#[test]
fn uuid_read_consumes_only_its_frame() {
    let uuids = vec![uuid::Uuid::nil(), uuid::Uuid::max()];
    let mut bytes = uuid::Uuid::write(uuids.clone(), 0, chrono::Duration::zero()).unwrap();
    let frame_len = bytes.len();
    bytes.extend_from_slice(&i64::write(vec![7i64, 8], 0, chrono::Duration::zero()).unwrap());

    let mut cursor = std::io::Cursor::new(&bytes[..]);
    let mut reader = uuid::Uuid::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(cursor.position() as usize, frame_len);
    assert_eq!(uuid::Uuid::reader_len(&mut reader).unwrap(), 2);
    assert_eq!(uuid::Uuid::get(&mut reader, 1).unwrap().unwrap(), uuid::Uuid::max());

    let mut nums = i64::read(&mut cursor, 0, chrono::Duration::zero()).unwrap();
    assert_eq!(i64::get(&mut nums, 1).unwrap().unwrap(), 8);
}

fn roundtrip_seq<T>(data: Vec<T>) -> Vec<T>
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
fn uuid_first_in_tuple_roundtrip() {
    let data: Vec<(uuid::Uuid, i64)> = vec![(uuid::Uuid::nil(), 1), (uuid::Uuid::max(), 2)];
    assert_eq!(roundtrip_seq(data.clone()), data);
}

#[test]
fn uuid_tuple_with_string_roundtrip() {
    let data: Vec<(uuid::Uuid, String)> = vec![
        (uuid::Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap(), "a".into()),
        (uuid::Uuid::nil(), "b".into()),
    ];
    assert_eq!(roundtrip_seq(data.clone()), data);
}

#[test]
fn uuid_map_key_roundtrip() {
    let data: Vec<std::collections::BTreeMap<uuid::Uuid, i64>> = vec![
        std::collections::BTreeMap::from([(uuid::Uuid::nil(), 1)]),
        std::collections::BTreeMap::from([(uuid::Uuid::max(), 2), (uuid::Uuid::nil(), 3)]),
    ];
    assert_eq!(roundtrip_seq(data.clone()), data);
}

//! The u64 filter domain: equality, ranges, and inclusion reach the full
//! unsigned range, out-of-domain i64 targets match nothing, and the typed
//! builders refuse to wrap.
use crate as pco_pack;
use crate::{Filter, FilterMask, NumberReader, PcoFilter, PcoPack, PcoSerde, U64Filter};
use serde_json::json;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct HashRow {
    id: u64,
    label: String,
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
#[pco_pack(index = [bucket])]
struct BucketRow {
    bucket: u64,
    value: i64,
}

const UPPER: u64 = 1 << 63;
const HUGE: u64 = u64::MAX - 42;

fn rows() -> Vec<HashRow> {
    vec![
        HashRow { id: 0, label: "zero".into() },
        HashRow { id: 5, label: "five".into() },
        HashRow { id: UPPER, label: "boundary".into() },
        HashRow { id: HUGE, label: "huge".into() },
    ]
}

fn filter_ids(query: serde_json::Value) -> Vec<u64> {
    let bytes = HashRow::serialize(rows()).unwrap();
    HashRow::filter_bytes(&bytes, query, &[]).unwrap().into_iter().map(|r| r.id).collect()
}

#[test]
fn equality_above_i64_max_matches_its_own_row() {
    assert_eq!(filter_ids(json!({"id": UPPER})), vec![UPPER]);
    assert_eq!(filter_ids(json!({"id": HUGE})), vec![HUGE]);
    // Small targets keep working through the unsigned variants.
    assert_eq!(filter_ids(json!({"id": 5})), vec![5]);
}

#[test]
fn negative_targets_match_nothing_instead_of_zero() {
    // The old coercion aliased -5 onto row 0; that row exists here so an
    // aliasing bug would return it.
    assert!(filter_ids(json!({"id": -5})).is_empty());
    assert!(filter_ids(json!({"id": {"start": -10, "end": -1}})).is_empty());
    // Fractional endpoints obey the same rule as integer ones.
    assert!(filter_ids(json!({"id": {"start": -10.0, "end": -1.0}})).is_empty());
    assert!(filter_ids(json!({"id": {"start": -10.5, "end": -1.5}})).is_empty());
    assert!(filter_ids(json!({"id": [-7, -1]})).is_empty());
}

#[test]
fn ranges_reach_the_upper_half() {
    assert_eq!(filter_ids(json!({"id": {"start": UPPER, "end": HUGE}})), vec![UPPER, HUGE]);
    // A range entirely above i64::MAX must not clamp onto the top i64 row.
    assert_eq!(filter_ids(json!({"id": {"start": UPPER + 1, "end": u64::MAX}})), vec![HUGE]);
    // Legacy signed-domain ranges keep their old shape and semantics.
    assert_eq!(filter_ids(json!({"id": {"start": 0, "end": 5}})), vec![0, 5]);
    // A negative start clamps to the domain floor, matching set intent.
    assert_eq!(filter_ids(json!({"id": {"start": -10, "end": 5}})), vec![0, 5]);
    // Straddling i64::MAX resolves unsigned, so both halves survive.
    assert_eq!(filter_ids(json!({"id": {"start": 5, "end": HUGE}})), vec![5, UPPER, HUGE]);
    // A negative start still clamps to the floor when the end is unsigned.
    assert_eq!(filter_ids(json!({"id": {"start": -10, "end": HUGE}})), vec![0, 5, UPPER, HUGE]);
    // An inverted pair resolves unsigned and matches nothing.
    assert!(filter_ids(json!({"id": {"start": HUGE, "end": 5}})).is_empty());
    // The same clamp holds through fractional endpoints.
    assert_eq!(filter_ids(json!({"id": {"start": -10.5, "end": 5.5}})), vec![0, 5]);
}

#[test]
fn inclusion_lists_span_the_boundary() {
    assert_eq!(filter_ids(json!({"id": [5, HUGE]})), vec![5, HUGE]);
    assert_eq!(filter_ids(json!({"id": [0, UPPER, HUGE]})), vec![0, UPPER, HUGE]);
}

#[test]
fn out_of_domain_float_target_errors_instead_of_saturating() {
    let bytes = HashRow::serialize(rows()).unwrap();
    let err = HashRow::filter_bytes(&bytes, json!({"id": 34e37}), &[]).unwrap_err();
    assert!(err.to_string().contains("u64 range"), "unexpected error: {err}");
}

#[test]
fn index_column_uses_the_unsigned_domain() {
    let data = vec![
        BucketRow { bucket: 5, value: 100 },
        BucketRow { bucket: UPPER, value: 200 },
        BucketRow { bucket: 5, value: 300 },
    ];
    let bytes = BucketRow::serialize(data).unwrap();

    let hits = BucketRow::filter_bytes(&bytes, json!({"bucket": UPPER}), &[]).unwrap();
    assert_eq!(hits.iter().map(|r| r.value).collect::<Vec<_>>(), vec![200]);

    // The typed builder now names the unsigned domain end to end.
    type BucketFilter = <BucketRow as PcoPack>::Filter;
    let typed = BucketFilter::new(U64Filter::Range { start: UPPER, end: u64::MAX });
    let hits = BucketRow::filter_bytes(&bytes, typed, &[]).unwrap();
    assert_eq!(hits.iter().map(|r| r.value).collect::<Vec<_>>(), vec![200]);
}

#[test]
fn resolve_filter_picks_the_right_domain_variant() {
    let resolved = |v: serde_json::Value| <u64 as PcoFilter>::resolve_filter("", &v).unwrap().filter;
    assert!(matches!(resolved(json!(HUGE)), Filter::U64(HUGE)));
    // Negative integers stay in the i64 domain, where the u64 arms reject.
    assert!(matches!(resolved(json!(-5)), Filter::I64(-5)));
    // Integral floats widen into the unsigned domain like JSON integers.
    assert!(matches!(resolved(json!(3.0)), Filter::U64(3)));
    assert!(matches!(resolved(json!(-2.5)), Filter::I64(v) if v < 0));
    assert!(matches!(resolved(json!({"start": UPPER, "end": HUGE})), Filter::RangeU64(r) if r == (UPPER..=HUGE)));
    assert!(matches!(resolved(json!({"start": 0, "end": 9})), Filter::Range(r) if r == (0..=9)));
    // Mixed-domain endpoints resolve unsigned.
    assert!(matches!(resolved(json!({"start": 5, "end": HUGE})), Filter::RangeU64(r) if r == (5..=HUGE)));
    assert!(matches!(resolved(json!({"start": -10, "end": HUGE})), Filter::RangeU64(r) if r == (0..=HUGE)));
    // An inverted pair is preserved, not swapped or clamped.
    assert!(matches!(resolved(json!({"start": HUGE, "end": 5})), Filter::RangeU64(r)
            if *r.start() == HUGE && *r.end() == 5));
    // Fractional ends below the domain resolve i64, matching nothing.
    assert!(matches!(resolved(json!({"start": -10.5, "end": -1.5})), Filter::Range(r) if r == (-10..=-1)));
    // Fractional ranges with an in-domain end still resolve unsigned.
    assert!(
        matches!(resolved(json!({"start": 2.5, "end": 1e19})), Filter::RangeU64(r) if r == (2..=10000000000000000000))
    );
    assert!(matches!(resolved(json!([5u64, HUGE])), Filter::InclusionU64(_)));
    assert!(matches!(resolved(json!([-5i64, 5])), Filter::InclusionI64(_)));
}

#[test]
fn filter_match_rejects_wrap_around_aliasing() {
    // The historical bug: an i64::MIN target wrapped onto the row 2^63.
    assert!(!<u64 as PcoFilter>::filter_match(&UPPER, &Filter::I64(i64::MIN)));
    assert!(<u64 as PcoFilter>::filter_match(&UPPER, &Filter::U64(UPPER)));
    assert!(<u64 as PcoFilter>::filter_match(&UPPER, &Filter::RangeU64(UPPER..=u64::MAX)));
    assert!(<u64 as PcoFilter>::filter_match(&HUGE, &Filter::InclusionU64([HUGE].into_iter().collect())));
    assert!(<u64 as PcoFilter>::filter_match(&UPPER, &Filter::FloatRange(UPPER as f64..=HUGE as f64)));
    // A float range entirely below the domain matches nothing, not row 0.
    assert!(!<u64 as PcoFilter>::filter_match(&0, &Filter::FloatRange(-5.0..=-1.0)));
}

#[test]
fn normalize_downgrades_single_element_unsigned_filters() {
    let mut range = Filter::RangeU64(7..=7);
    range.normalize();
    assert!(matches!(range, Filter::U64(7)));

    let mut inclusion = Filter::InclusionU64([9].into_iter().collect());
    inclusion.normalize();
    assert!(matches!(inclusion, Filter::U64(9)));
}

#[test]
fn metadata_excludes_uses_exact_unsigned_bounds() {
    // exact=1 prefix: all rows fit in i64, so above-domain targets skip.
    let blob = u64::write(vec![1u64, 2, 3], 0, chrono::Duration::zero()).unwrap();
    assert!(u64::metadata_excludes(&blob, &Filter::U64(UPPER)));
    assert!(u64::metadata_excludes(&blob, &Filter::U64(0)));
    assert!(!u64::metadata_excludes(&blob, &Filter::U64(2)));
    assert!(u64::metadata_excludes(&blob, &Filter::RangeU64(UPPER..=u64::MAX)));
    assert!(!u64::metadata_excludes(&blob, &Filter::InclusionU64([0, 2].into_iter().collect())));
    assert!(u64::metadata_excludes(&blob, &Filter::InclusionU64([UPPER, u64::MAX].into_iter().collect())));

    // exact=0 prefix across the boundary: pruning must defer to the rows.
    let straddling = vec![i64::MAX as u64, UPPER, HUGE];
    let blob = u64::write(straddling.clone(), 0, chrono::Duration::zero()).unwrap();
    assert!(!u64::metadata_excludes(&blob, &Filter::U64(0)));

    // And the runtime filter still returns the right rows from that blob.
    let mut reader = NumberReader { values: Arc::from(straddling), index: 0 };
    let mut mask = FilterMask::ones(3);
    u64::filter_bulk(&mut reader, 0, &Filter::U64(HUGE), &mut mask).unwrap();
    assert_eq!(mask.count_ones(), 1);
}

#[test]
fn signed_leaves_answer_unsigned_variants_without_panicking() {
    // A hand-built unsigned target may reach a signed column; rows and
    // targets outside the domain match nothing, never a wrapped alias.
    assert!(<i64 as PcoFilter>::filter_match(&5, &Filter::U64(5)));
    assert!(!<i64 as PcoFilter>::filter_match(&5, &Filter::U64(UPPER)));
    assert!(!<i64 as PcoFilter>::filter_match(&-5, &Filter::U64(5)));
    assert!(!<i8 as PcoFilter>::filter_match(&127, &Filter::U64(128)));
    assert!(<i64 as PcoFilter>::filter_match(&i64::MAX, &Filter::RangeU64(i64::MAX as u64..=HUGE)));
    assert!(!<i64 as PcoFilter>::filter_match(&-5, &Filter::RangeU64(0..=5)));
    // The checked conversion stops a negative row's huge cast image.
    assert!(!<i64 as PcoFilter>::filter_match(&-1, &Filter::RangeU64(UPPER..=u64::MAX)));
    assert!(<u32 as PcoFilter>::filter_match(&7, &Filter::InclusionU64([7, UPPER].into_iter().collect())));
    assert!(!<i32 as PcoFilter>::filter_match(&-7, &Filter::InclusionU64([7, UPPER].into_iter().collect())));

    // The bulk scan agrees with filter_match.
    let mut reader = NumberReader { values: Arc::from(vec![5i64, -5, i64::MAX]), index: 0 };
    let mut mask = FilterMask::ones(3);
    i64::filter_bulk(&mut reader, 0, &Filter::U64(5), &mut mask).unwrap();
    assert_eq!(mask.count_ones(), 1);

    // Bounds prune out-of-domain targets the same way.
    let blob = i64::write(vec![5i64, 10], 0, chrono::Duration::zero()).unwrap();
    assert!(i64::metadata_excludes(&blob, &Filter::U64(20)));
    assert!(i64::metadata_excludes(&blob, &Filter::U64(UPPER)));
    assert!(!i64::metadata_excludes(&blob, &Filter::U64(5)));
    let negative = i64::write(vec![-5i64, -1], 0, chrono::Duration::zero()).unwrap();
    assert!(i64::metadata_excludes(&negative, &Filter::U64(0)));
    assert!(i64::metadata_excludes(&negative, &Filter::RangeU64(0..=u64::MAX)));
}

#[test]
fn typed_builders_refuse_wrapping_and_offer_unsigned_paths() {
    use crate::I64Filter;
    // The signed builders refuse out-of-domain values instead of wrapping.
    assert!(I64Filter::try_from(5u64).is_ok());
    assert!(I64Filter::try_from(UPPER).is_err());
    assert!(I64Filter::try_from(vec![1u64, UPPER]).is_err());
    assert!(I64Filter::try_from([1u64, 2]).is_ok());

    // The unsigned enum round-trips through the same JSON the query path reads.
    let filter = U64Filter::Equal(UPPER);
    let value = serde_json::to_value(&filter).unwrap();
    assert_eq!(value, json!(9223372036854775808u64));
    let parsed: U64Filter = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, U64Filter::Equal(UPPER));
}

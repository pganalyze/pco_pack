use super::*;

#[derive(Clone, Default)]
pub struct NumberWriter<T> {
    pub values: Vec<T>,
}

#[derive(Clone, Debug)]
pub struct NumberReader<T> {
    pub values: Arc<[T]>,
    pub index: usize,
}

impl<T> Default for NumberReader<T> {
    fn default() -> Self {
        Self { values: Arc::new([]), index: 0 }
    }
}

// The serde half pairs with either the generic i64-domain filter impl or,
// for u64, the hand-written unsigned-domain impl below.
macro_rules! impl_pco_number {
    ($t:ty, $filter_variant:ident, $bounds_kind:ident, $bits:literal, $signed:literal) => {
        impl_pco_serde_number!($t, $bounds_kind, $bits, $signed);
        impl_pco_int_filter!($t, $filter_variant);
    };
}

macro_rules! impl_pco_serde_number {
    ($t:ty, $bounds_kind:ident, $bits:literal, $signed:literal) => {
        impl PcoSerde for $t {
            type Writer = NumberWriter<$t>;
            type Reader = NumberReader<$t>;

            fn type_desc() -> TypeDesc {
                TypeDesc::Int { bits: $bits, signed: $signed }
            }

            const HAS_BOUNDS_HEADER: bool = true;

            fn write(data: Vec<$t>, _float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
                let config = pco_util::config();
                let body = pco::standalone::simple_compress(&data, &config)?;
                let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + body.len());
                // Exact bounds prefix. `exact` drops to 0 only when a u64 column
                // crosses i64::MAX, where the i64 projection filters use stops
                // being contiguous; narrower types always fit.
                match bounds::fold_int_bounds(&data) {
                    Some((min, max)) => bounds::push_bounds(
                        &mut out,
                        bounds::BoundsKind::$bounds_kind,
                        <$t>::MIN != 0 || max <= (i64::MAX as $t),
                        min as i64,
                        max as i64,
                        0,
                    ),
                    // Inverted empty-column sentinel; the bounds checks never skip on it.
                    None => bounds::push_bounds(&mut out, bounds::BoundsKind::$bounds_kind, true, 1, 0, 0),
                }
                out.extend_from_slice(&body);
                Ok(out)
            }

            fn read(
                src: &mut Cursor<&[u8]>, _float_round: u32, _time_round: chrono::Duration,
            ) -> anyhow::Result<Self::Reader> {
                let buf = *src.get_ref();
                let mut pos = src.position() as usize;
                if pos >= buf.len() {
                    return Ok(NumberReader { values: Vec::new().into(), index: 0 });
                }
                pos = bounds::strip_prefix(buf, pos);
                src.set_position(pos as u64);
                if pos >= buf.len() {
                    return Ok(NumberReader { values: Vec::new().into(), index: 0 });
                }
                if buf[pos] == float_round::FLOAT_ROUND_MAGIC && buf.len() > pos + 1 {
                    let decimals = buf[pos + 1] as u32;
                    // `float_round` is compile-time capped; an out-of-range decimals
                    // byte is corruption, and unrounding it would overflow the scale.
                    anyhow::ensure!(
                        decimals <= float_round::MAX_FLOAT_ROUND_PRECISION,
                        "corrupt float_round decimals {decimals}"
                    );
                    src.set_position((pos + 2) as u64);
                    let i64_vals = pco_util::decompress::<i64>(src)?;
                    if !i64_vals.is_empty() {
                        let f64_vals: Vec<f64> =
                            i64_vals.into_iter().map(|v| float_round::unround_float(v, decimals)).collect();
                        let coerced: Vec<$t> =
                            f64_vals.into_iter().map(|v| <$t as CoercibleNumber>::coerce_from_float(v)).collect();
                        return Ok(NumberReader { values: coerced.into(), index: 0 });
                    }
                }
                let vals = pco_util::decompress_as::<$t>(src)?;
                if vals.is_empty() {
                    return Ok(NumberReader { values: Vec::new().into(), index: 0 });
                }
                Ok(NumberReader { values: vals.into(), index: 0 })
            }

            fn reader_len(reader: &mut Self::Reader) -> anyhow::Result<usize> {
                Ok(reader.values.len())
            }

            fn get(reader: &mut Self::Reader, index: usize) -> anyhow::Result<Option<Self>> {
                Ok(reader.values.get(index).copied())
            }

            /// Typed gather over the decoded value buffer: fully selected mask
            /// words extend contiguously, no per-row dispatch.
            fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> anyhow::Result<()> {
                gather_mask_copy(&reader.values, mask, out);
                Ok(())
            }

            /// Rules the column out without decompression, using the write-time
            /// bounds prefix; no prefix, a foreign kind, or an inexact fold all
            /// answer false.
            fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
                bounds::int_bounds_excludes::<$t>(compressed, filter, bounds::BoundsKind::$bounds_kind)
            }
        }
    };
}

macro_rules! impl_pco_int_filter {
    ($t:ty, $filter_variant:ident) => {
        impl PcoFilter for $t {
            fn filter_bulk(
                reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask,
            ) -> Result<()> {
                match filter {
                    // Int resolution never emits Filter::F64 (see bounds.rs).
                    Filter::I64(_) => {
                        let tv = <$t as CoercibleNumber>::coerce_from(filter);
                        matches.build_with_and(&reader.values, |val| *val == tv)
                    }
                    Filter::Range(range) => matches.build_with_and(&reader.values, move |val| {
                        <$t as RangeCoercibleNumberExt>::matches_range(val, range)
                    }),
                    Filter::FloatRange(range) => {
                        let start = *range.start() as i64;
                        let end = *range.end() as i64;
                        matches.build_with_and(&reader.values, move |val| {
                            <$t as RangeCoercibleNumberExt>::matches_range(val, &(start..=end))
                        })
                    }
                    Filter::InclusionI64(values) => matches.build_with_and(&reader.values, move |val| {
                        values.contains(&{ <$t as RangeCoercibleNumber>::to_i64(val) })
                    }),
                    Filter::InclusionF64(values) => {
                        let vals = values.as_slice();
                        matches.build_with_and(&reader.values, move |val| {
                            let fval = <$t as RangeCoercibleNumber>::to_f64_val(val);
                            vals.iter().any(|v| (fval - v).abs() < f64::EPSILON)
                        })
                    }
                    // The index dispatch admits the full numeric variant
                    // set to every width, so unsigned targets resolve even
                    // on signed columns: rows without an exact unsigned
                    // image match nothing, hence the checked conversion.
                    Filter::U64(target) => {
                        let target = *target;
                        matches
                            .build_with_and(&reader.values, move |val| u64::try_from(*val).is_ok_and(|v| v == target))
                    }
                    Filter::RangeU64(range) => {
                        let (start, end) = (*range.start(), *range.end());
                        matches.build_with_and(&reader.values, move |val| {
                            u64::try_from(*val).is_ok_and(|v| v >= start && v <= end)
                        })
                    }
                    Filter::InclusionU64(values) => matches.build_with_and(&reader.values, move |val| {
                        u64::try_from(*val).is_ok_and(|v| values.contains(&v))
                    }),
                    _ => unreachable!("unsupported number filter: {filter:?}"),
                }
                Ok(())
            }

            fn filter_nested(
                _reader: &mut Self::Reader, _path: &[usize], _filter: &Filter, _matches: &mut FilterMask,
            ) -> Result<()> {
                unreachable!("filter_nested not supported for {}", stringify!($t));
            }

            fn filter_match(value: &Self, filter: &Filter) -> bool {
                match filter {
                    Filter::I64(_) => *value == <$t as CoercibleNumber>::coerce_from(filter),
                    Filter::Range(range) => <$t as RangeCoercibleNumberExt>::matches_range(value, range),
                    Filter::FloatRange(range) => {
                        let start = *range.start() as i64;
                        let end = *range.end() as i64;
                        <$t as RangeCoercibleNumberExt>::matches_range(value, &(start..=end))
                    }
                    Filter::InclusionI64(values) => {
                        let val: i64 = <$t as RangeCoercibleNumber>::to_i64(value);
                        values.contains(&val)
                    }
                    Filter::InclusionF64(values) => {
                        let fval = <$t as RangeCoercibleNumber>::to_f64_val(value);
                        values.iter().any(|v| (fval - v).abs() < f64::EPSILON)
                    }
                    // Same unsigned-domain rule as the bulk arms.
                    Filter::U64(target) => u64::try_from(*value).is_ok_and(|v| v == *target),
                    Filter::RangeU64(range) => u64::try_from(*value).is_ok_and(|v| range.contains(&v)),
                    Filter::InclusionU64(values) => u64::try_from(*value).is_ok_and(|v| values.contains(&v)),
                    _ => *value == <$t as CoercibleNumber>::coerce_from(filter),
                }
            }

            fn resolve_filter(path: &str, json: &serde_json::Value) -> ::anyhow::Result<ResolvedFilter> {
                if !path.is_empty() {
                    return Err(::anyhow::anyhow!("Field '{}' is a numeric leaf and cannot contain nested path", path));
                }
                if let serde_json::Value::Object(obj) = json {
                    if let (Some(start_val), Some(end_val)) = (obj.get("start"), obj.get("end")) {
                        let start =
                            start_val.as_i64().or_else(|| start_val.as_f64().map(|f| f as i64)).with_context(|| {
                                format!("Range start must be a number, got {}", json_type_name(start_val))
                            })?;
                        let end = end_val
                            .as_i64()
                            .or_else(|| end_val.as_f64().map(|f| f as i64))
                            .with_context(|| format!("Range end must be a number, got {}", json_type_name(end_val)))?;
                        return Ok(ResolvedFilter { path: vec![0], filter: Filter::Range(start..=end) });
                    }
                }
                if let serde_json::Value::Array(arr) = json {
                    let ints: Vec<i64> = arr.iter().filter_map(|v| v.as_i64()).collect();
                    if ints.len() == arr.len() {
                        return Ok(ResolvedFilter {
                            path: vec![0],
                            filter: Filter::InclusionI64(ints.into_iter().collect()),
                        });
                    }
                    let floats: Vec<f64> = arr.iter().filter_map(|v| v.as_f64()).collect();
                    if floats.len() == arr.len() {
                        return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionF64(floats) });
                    }
                }
                let value = json.as_i64().or_else(|| json.as_f64().map(|f| f as i64));
                let value = value.with_context(|| format!("Expected numeric value, got {}", json_type_name(json)))?;
                Ok(ResolvedFilter { path: vec![0], filter: Filter::$filter_variant(value) })
            }
        }
    };
}

impl_pco_number!(u8, I64, U8, 8, false);
impl_pco_number!(u16, I64, U16, 16, false);
impl_pco_number!(u32, I64, U32, 32, false);
// u64 pairs with the unsigned-domain PcoFilter below, not the generic one.
impl_pco_serde_number!(u64, U64, 64, false);
impl_pco_number!(i8, I64, I8, 8, true);
impl_pco_number!(i16, I64, I16, 16, true);
impl_pco_number!(i32, I64, I32, 32, true);
impl_pco_number!(i64, I64, I64, 64, true);

/// A u64 row against an i64-domain range: rows above the end can never
/// qualify (the end is `i64::MAX` at most), and remaining rows compare in
/// their exact i64 image, so nothing wraps onto the upper half.
fn u64_in_i64_range(value: u64, start: i64, end: i64) -> bool {
    end >= 0 && value <= end as u64 && (value as i64) >= start
}

/// Float-range endpoints clamped into the u64 domain by truncation; an
/// inverted pair or an end below the domain floor matches no rows.
fn u64_in_float_range(value: u64, range: &RangeInclusive<f64>) -> bool {
    (*range.end() as i64) >= 0 && value >= range.start().max(0.0) as u64 && value <= range.end().max(0.0) as u64
}

/// One endpoint of a JSON range against a u64 column: negatives clamp to
/// the domain floor (no row sits below it), fractional values truncate as
/// the i64 columns do, and values above `u64::MAX` are rejected rather
/// than saturated onto the top row.
fn u64_query_endpoint(value: &serde_json::Value, label: &str) -> anyhow::Result<u64> {
    if let Some(v) = value.as_u64() {
        return Ok(v);
    }
    if let Some(v) = value.as_i64() {
        return Ok(v.max(0) as u64);
    }
    if let Some(v) = value.as_f64() {
        anyhow::ensure!(v <= u64::MAX as f64, "{label} must be within the u64 range, got {v}");
        return Ok(v.max(0.0) as u64);
    }
    anyhow::bail!("{label} must be a number, got {}", json_type_name(value));
}

/// Range endpoint for the below-domain fallback: numbers truncate toward
/// zero into the i64 domain, non-numbers are rejected. Only the end's
/// sign reaches the bulk guard, so saturation cannot distort the answer.
fn i64_query_endpoint(value: &serde_json::Value, label: &str) -> anyhow::Result<i64> {
    if let Some(v) = value.as_i64() {
        return Ok(v);
    }
    if let Some(v) = value.as_u64() {
        return Ok(v.min(i64::MAX as u64) as i64);
    }
    if let Some(v) = value.as_f64() {
        return Ok(v as i64);
    }
    anyhow::bail!("{label} must be a number, got {}", json_type_name(value));
}

/// u64 filters run in the native unsigned domain. The i64-domain variants
/// stay accepted for compatibility, but a negative target matches nothing
/// rather than aliasing onto zero, and values above `i64::MAX` are only
/// reachable through `Filter::U64`, `Filter::RangeU64`, and
/// `Filter::InclusionU64`.
impl PcoFilter for u64 {
    fn filter_bulk(reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        match filter {
            Filter::U64(target) => {
                let target = *target;
                matches.build_with_and(&reader.values, move |val| *val == target)
            }
            Filter::RangeU64(range) => {
                let (start, end) = (*range.start(), *range.end());
                matches.build_with_and(&reader.values, move |val| *val >= start && *val <= end)
            }
            Filter::InclusionU64(values) => matches.build_with_and(&reader.values, |val| values.contains(val)),
            Filter::I64(target) => {
                // A negative target cannot name any u64 row; answer at call
                // time so the row loop stays a branchless equality scan.
                let Ok(target) = u64::try_from(*target) else {
                    matches.fill(false);
                    return Ok(());
                };
                matches.build_with_and(&reader.values, move |val| *val == target)
            }
            Filter::Range(range) => {
                let (start, end) = (*range.start(), *range.end());
                if end < 0 {
                    matches.fill(false);
                    return Ok(());
                }
                let end_u = end as u64;
                matches.build_with_and(&reader.values, move |val| *val <= end_u && (*val as i64) >= start)
            }
            Filter::FloatRange(range) => {
                // Same end rule as the integer-range arm: an end below
                // the domain floor has no rows, not a clamped row-0 match.
                if (*range.end() as i64) < 0 {
                    matches.fill(false);
                    return Ok(());
                }
                let start = range.start().max(0.0) as u64;
                let end = range.end().max(0.0) as u64;
                matches.build_with_and(&reader.values, move |val| *val >= start && *val <= end)
            }
            Filter::InclusionI64(values) => {
                // With no negative targets a wrapped upper-half value (always
                // negative as i64) can never hit, so the fast path drops the
                // per-row domain guard entirely.
                if values.iter().all(|t| *t >= 0) {
                    matches.build_with_and(&reader.values, move |val| values.contains(&(*val as i64)))
                } else {
                    matches.build_with_and(&reader.values, move |val| {
                        *val <= i64::MAX as u64 && values.contains(&(*val as i64))
                    })
                }
            }
            Filter::InclusionF64(values) => {
                let vals = values.as_slice();
                matches.build_with_and(&reader.values, move |val| {
                    let fval = <u64 as RangeCoercibleNumber>::to_f64_val(val);
                    vals.iter().any(|v| (fval - v).abs() < f64::EPSILON)
                })
            }
            _ => unreachable!("unsupported number filter: {filter:?}"),
        }
        Ok(())
    }

    fn filter_nested(
        _reader: &mut Self::Reader, _path: &[usize], _filter: &Filter, _matches: &mut FilterMask,
    ) -> Result<()> {
        unreachable!("filter_nested not supported for u64");
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        match filter {
            Filter::U64(target) => *value == *target,
            Filter::RangeU64(range) => range.contains(value),
            Filter::InclusionU64(values) => values.contains(value),
            Filter::I64(target) => *target >= 0 && *value == *target as u64,
            Filter::Range(range) => u64_in_i64_range(*value, *range.start(), *range.end()),
            Filter::FloatRange(range) => u64_in_float_range(*value, range),
            Filter::InclusionI64(values) => *value <= i64::MAX as u64 && values.contains(&(*value as i64)),
            Filter::InclusionF64(values) => {
                let fval = <u64 as RangeCoercibleNumber>::to_f64_val(value);
                values.iter().any(|v| (fval - v).abs() < f64::EPSILON)
            }
            _ => unreachable!("unsupported number filter: {filter:?}"),
        }
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> anyhow::Result<ResolvedFilter> {
        if !path.is_empty() {
            return Err(::anyhow::anyhow!("Field '{}' is a numeric leaf and cannot contain nested path", path));
        }
        if let serde_json::Value::Object(obj) = json
            && let (Some(start_val), Some(end_val)) = (obj.get("start"), obj.get("end"))
        {
            // Signed endpoints stay in the i64 domain so a range below
            // zero matches nothing instead of clamping onto row zero.
            // Fractional endpoints follow the same rule.
            let filter = match (start_val.as_i64(), end_val.as_i64()) {
                (Some(s), Some(e)) => Filter::Range(s..=e),
                _ if end_val.as_f64().is_some_and(|e| (e as i64) < 0) => Filter::Range(
                    i64_query_endpoint(start_val, "Range start")?..=i64_query_endpoint(end_val, "Range end")?,
                ),
                _ => Filter::RangeU64(
                    u64_query_endpoint(start_val, "Range start")?..=u64_query_endpoint(end_val, "Range end")?,
                ),
            };
            return Ok(ResolvedFilter { path: vec![0], filter });
        }
        if let serde_json::Value::Array(arr) = json {
            let uints: Vec<u64> = arr.iter().filter_map(|v| v.as_u64()).collect();
            if uints.len() == arr.len() {
                let values = uints.into_iter().collect();
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionU64(values) });
            }
            let ints: Vec<i64> = arr.iter().filter_map(|v| v.as_i64()).collect();
            if ints.len() == arr.len() {
                let values = ints.into_iter().collect();
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionI64(values) });
            }
            let floats: Vec<f64> = arr.iter().filter_map(|v| v.as_f64()).collect();
            if floats.len() == arr.len() {
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionF64(floats) });
            }
        }
        if let Some(target) = json.as_u64() {
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::U64(target) });
        }
        // Negative targets stay in the i64 domain, where the bulk filter
        // answers "no rows" instead of aliasing onto zero.
        if let Some(target) = json.as_i64().filter(|v| *v < 0) {
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::I64(target) });
        }
        if let Some(target) = json.as_f64() {
            if target < 0.0 {
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::I64(target as i64) });
            }
            anyhow::ensure!(target <= u64::MAX as f64, "value {target} is outside the u64 range");
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::U64(target as u64) });
        }
        Err(::anyhow::anyhow!("Expected numeric value, got {}", json_type_name(json)))
    }
}

pub trait CoercibleNumber: Sized {
    fn coerce_from(filter: &Filter) -> Self;
    fn coerce_from_int(val: i64) -> Self;
    fn coerce_from_u64(val: u64) -> Self {
        Self::coerce_from_int(val as i64)
    }
    fn coerce_from_float(val: f64) -> Self;
}

macro_rules! impl_coercible_int {
    ($t:ty, $min_i64:expr, $max_i64:expr) => {
        impl CoercibleNumber for $t {
            #[inline]
            fn coerce_from(filter: &Filter) -> Self {
                if let Filter::I64(val) = filter {
                    if *val < $min_i64 {
                        Self::MIN
                    } else if *val > $max_i64 {
                        Self::MAX
                    } else {
                        *val as Self
                    }
                } else {
                    unreachable!("unsupported filter variant {:?} for integer type", filter)
                }
            }

            #[inline]
            fn coerce_from_int(val: i64) -> Self {
                if val < $min_i64 {
                    Self::MIN
                } else if val > $max_i64 {
                    Self::MAX
                } else {
                    val as Self
                }
            }

            #[inline]
            fn coerce_from_u64(val: u64) -> Self {
                let max_u64 = $max_i64 as u64;
                if val > max_u64 { Self::MAX } else { Self::coerce_from_int(val as i64) }
            }

            #[inline]
            fn coerce_from_float(val: f64) -> Self {
                if val.is_infinite() && val > 0.0 {
                    return Self::MAX;
                }
                if val.is_infinite() && val < 0.0 {
                    return Self::MIN;
                }
                let ival = val as i64;
                if ival < $min_i64 {
                    Self::MIN
                } else if ival > $max_i64 {
                    Self::MAX
                } else {
                    ival as Self
                }
            }
        }
    };
}
impl_coercible_int!(u8, 0, u8::MAX as i64);
impl_coercible_int!(u16, 0, u16::MAX as i64);
impl_coercible_int!(u32, 0, u32::MAX as i64);
impl_coercible_int!(i8, i8::MIN as i64, i8::MAX as i64);
impl_coercible_int!(i16, i16::MIN as i64, i16::MAX as i64);
impl_coercible_int!(i32, i32::MIN as i64, i32::MAX as i64);
impl_coercible_int!(i64, i64::MIN, i64::MAX);

// Custom impl for u64: must handle values > i64::MAX without wrapping through i64
impl CoercibleNumber for u64 {
    #[inline]
    fn coerce_from(filter: &Filter) -> Self {
        if let Filter::I64(val) = filter {
            if *val < 0 { 0 } else { *val as u64 }
        } else {
            unreachable!("unsupported filter variant {:?} for u64", filter)
        }
    }

    #[inline]
    fn coerce_from_int(val: i64) -> Self {
        if val < 0 { 0 } else { val as u64 }
    }

    #[inline]
    fn coerce_from_u64(val: u64) -> Self {
        val
    }

    #[inline]
    fn coerce_from_float(val: f64) -> Self {
        if val.is_infinite() && val > 0.0 {
            return Self::MAX;
        }
        if val.is_infinite() && val < 0.0 {
            return 0;
        }
        val as u64
    }
}

pub trait RangeCoercibleNumber: Sized {
    fn range_bounds() -> (i64, i64);
    fn to_i64(&self) -> i64;
    fn to_f64_val(&self) -> f64;
}

macro_rules! impl_range_coercible_int {
    ($t:ty, $min:expr, $max:expr) => {
        impl RangeCoercibleNumber for $t {
            #[inline]
            fn range_bounds() -> (i64, i64) {
                ($min, $max)
            }
            #[inline]
            fn to_i64(&self) -> i64 {
                *self as i64
            }
            #[inline]
            fn to_f64_val(&self) -> f64 {
                *self as f64
            }
        }
    };
}
impl_range_coercible_int!(u8, i64::MIN, u8::MAX as i64);
impl_range_coercible_int!(u16, i64::MIN, u16::MAX as i64);
impl_range_coercible_int!(u32, i64::MIN, u32::MAX as i64);
impl_range_coercible_int!(u64, i64::MIN, i64::MAX);
impl_range_coercible_int!(i8, i8::MIN as i64, i8::MAX as i64);
impl_range_coercible_int!(i16, i16::MIN as i64, i16::MAX as i64);
impl_range_coercible_int!(i32, i32::MIN as i64, i32::MAX as i64);
impl_range_coercible_int!(i64, i64::MIN, i64::MAX);

pub trait RangeCoercibleNumberExt: RangeCoercibleNumber {
    fn matches_range(&self, range: &RangeInclusive<i64>) -> bool {
        let val = self.to_i64();
        *range.start() <= val && val <= *range.end()
    }
}
impl<T: RangeCoercibleNumber> RangeCoercibleNumberExt for T {}

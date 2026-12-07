use super::*;

impl PcoSerde for chrono::DateTime<chrono::Utc> {
    type Writer = NumberWriter<i64>;
    type Reader = NumberReader<i64>;

    fn type_desc() -> TypeDesc {
        TypeDesc::Time
    }

    const HAS_BOUNDS_HEADER: bool = true;

    fn write(data: Vec<Self>, _float_round: u32, time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
        let micros: Vec<i64> =
            data.into_iter().map(|dt| round_timestamp_us(dt.timestamp_micros(), time_round)).collect();
        i64::write(micros, 0, time_round)
    }

    fn write_borrowed(values: &[&Self], _float_round: u32, time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
        let micros: Vec<i64> = values.iter().map(|dt| round_timestamp_us(dt.timestamp_micros(), time_round)).collect();
        i64::write(micros, 0, time_round)
    }

    fn read(src: &mut Cursor<&[u8]>, float_round: u32, time_round: chrono::Duration) -> anyhow::Result<Self::Reader> {
        i64::read(src, float_round, time_round)
    }

    fn reader_len(reader: &mut Self::Reader) -> anyhow::Result<usize> {
        <i64 as PcoSerde>::reader_len(reader)
    }

    fn get(reader: &mut Self::Reader, index: usize) -> anyhow::Result<Option<Self>> {
        let micros = i64::get(reader, index)?;
        Ok(micros.map(|m| Self::from_timestamp_micros(m).unwrap_or(Self::UNIX_EPOCH)))
    }

    /// Typed gather over the stored µs buffer: one loop, no `Option`/dispatch
    /// per row. Mirrors `get` exactly, including the `UNIX_EPOCH` fallback for
    /// unrepresentable µs and `Default` for indices past the stored rows.
    fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> anyhow::Result<()> {
        let values = &reader.values;
        out.reserve(mask.count_ones().saturating_sub(out.len()));
        for_each_set_bit(mask, |index| {
            match values.get(index).copied() {
                Some(m) => out.push(Self::from_timestamp_micros(m).unwrap_or(Self::UNIX_EPOCH)),
                None => out.push(Self::default()),
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Timestamp columns store integer µs through `i64`, whose bounds prefix
    /// bounds the same values `filter_bulk` compares against.
    fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
        bounds::int_bounds_excludes::<i64>(compressed, filter, bounds::BoundsKind::I64)
    }
}

// Matches the behavior of chrono::DurationRound.
fn round_half_up(v: i64, g: i64) -> i64 {
    let q = v / g;
    let r = v % g;
    let half = g / 2;
    if r >= half || (r < 0 && (-r) > half) { q + 1 } else { q }
}

/// The µs granularity `time_round` corresponds to (`0` = no rounding).
pub(crate) fn granularity_us(time_round: chrono::Duration) -> i64 {
    if time_round.is_zero() { 0 } else { time_round.num_microseconds().unwrap_or(i64::MAX) }
}

/// The µs a `DateTime` column actually stores for `micros` under `time_round`
/// (rounded to the nearest multiple of the granularity; unrounded when zero).
fn round_timestamp_us(micros: i64, time_round: chrono::Duration) -> i64 {
    let g = granularity_us(time_round);
    if g > 0 { round_half_up(micros, g) * g } else { micros }
}

/// `start_at`/`end_at` chunk bounds matching the chunk's *stored* timestamp
/// column. Generated code calls this at **storage time**: the chunk-level
/// timestamp filter skips the per-row check when a chunk's bounds are fully
/// inside the query, which is only sound if the bounds share the column's
/// precision — so they are rounded exactly like the column values.
pub fn round_bounds_us(first: i64, last: i64, time_round: chrono::Duration) -> (i64, i64) {
    (round_timestamp_us(first, time_round), round_timestamp_us(last, time_round))
}

impl PcoFilter for chrono::DateTime<chrono::Utc> {
    fn filter_bulk(reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        match filter {
            Filter::I64(target_value) => {
                let target = *target_value;
                matches.build_with_and(&reader.values, move |&val| val == target)
            }
            Filter::Range(range) => {
                let start = *range.start();
                let end = *range.end();
                matches.build_with_and(&reader.values, move |&val| start <= val && val <= end)
            }
            Filter::FloatRange(range) => {
                let start = *range.start() as i64;
                let end = *range.end() as i64;
                matches.build_with_and(&reader.values, move |&val| start <= val && val <= end)
            }
            Filter::InclusionI64(values) => matches.build_with_and(&reader.values, move |&val| values.contains(&val)),
            _ => unreachable!("unsupported chrono::DateTime filter: {filter:?}"),
        }
        Ok(())
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        let ts = value.timestamp_micros();
        match filter {
            Filter::I64(target) => ts == *target,
            Filter::Range(range) => *range.start() <= ts && ts <= *range.end(),
            Filter::FloatRange(range) => {
                let start = *range.start() as i64;
                let end = *range.end() as i64;
                start <= ts && ts <= end
            }
            Filter::InclusionI64(values) => values.contains(&ts),
            _ => false,
        }
    }

    fn filter_nested(
        _reader: &mut Self::Reader, _path: &[usize], _filter: &Filter, _matches: &mut FilterMask,
    ) -> Result<()> {
        unreachable!("filter_nested not supported for chrono::DateTime");
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> ::anyhow::Result<ResolvedFilter> {
        if !path.is_empty() {
            return Err(::anyhow::anyhow!("Field '{}' is a timestamp leaf and cannot contain nested path", path));
        }
        if let serde_json::Value::Object(obj) = json
            && let (Some(start_val), Some(end_val)) = (obj.get("start"), obj.get("end"))
        {
            let start = parse_datetime_value(start_val, &sub_label(path, "start"))?;
            let end = parse_datetime_value(end_val, &sub_label(path, "end"))?;
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::Range(start..=end) });
        }
        if let serde_json::Value::Array(arr) = json {
            let mut values = Vec::with_capacity(arr.len());
            for (i, v) in arr.iter().enumerate() {
                match parse_datetime_value(v, &format!("{}[{}]", path, i)) {
                    Ok(val) => values.push(val),
                    Err(_) => {
                        return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionI64(Default::default()) });
                    }
                }
            }
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionI64(values.into_iter().collect()) });
        }

        let ts = parse_datetime_value(json, path)?;
        Ok(ResolvedFilter { path: vec![0], filter: Filter::I64(ts) })
    }
}

/// Error-message label for a sub-value of a filter value: ("ts", "start") -> "ts.start", ("", "start") -> "start".
fn sub_label(path: &str, part: &str) -> String {
    if path.is_empty() { part.to_string() } else { format!("{path}.{part}") }
}

/// Parse a JSON value into microseconds since epoch.
/// Supports:
/// - Integer (microseconds since epoch)
/// - String (RFC 3339 datetime format)
pub(crate) fn parse_datetime_value(json: &serde_json::Value, field_path: &str) -> Result<i64> {
    if let Some(val) = json.as_i64() {
        return Ok(val);
    }
    let Some(s) = json.as_str() else {
        let type_name = json_type_name(json);
        if field_path.is_empty() {
            anyhow::bail!("Expected integer (microseconds since epoch) or RFC 3339 string, got {type_name}")
        }
        anyhow::bail!(
            "Expected integer (microseconds since epoch) or RFC 3339 string for '{field_path}', got {type_name}"
        )
    };
    let dt = chrono::DateTime::<chrono::FixedOffset>::parse_from_str(s, "%+").with_context(|| {
        if field_path.is_empty() {
            format!("Failed to parse RFC 3339 datetime string: {s}")
        } else {
            format!("Failed to parse RFC 3339 datetime string for '{field_path}': {s}")
        }
    })?;
    Ok(dt.with_timezone(&chrono::Utc).timestamp_micros())
}

impl CoercibleNumber for chrono::DateTime<chrono::Utc> {
    fn coerce_from(filter: &Filter) -> Self {
        if let Filter::I64(val) = filter {
            Self::from_timestamp_micros(*val).unwrap_or(if *val < 0 { Self::MIN_UTC } else { Self::MAX_UTC })
        } else {
            unreachable!("unsupported filter variant {:?} for DateTime", filter)
        }
    }

    fn coerce_from_int(val: i64) -> Self {
        Self::from_timestamp_micros(val).unwrap_or(if val < 0 { Self::MIN_UTC } else { Self::MAX_UTC })
    }

    fn coerce_from_float(val: f64) -> Self {
        let micros = val as i64;
        Self::from_timestamp_micros(micros).unwrap_or(if micros < 0 { Self::MIN_UTC } else { Self::MAX_UTC })
    }
}

impl RangeCoercibleNumber for chrono::DateTime<chrono::Utc> {
    fn range_bounds() -> (i64, i64) {
        (i64::MIN, i64::MAX)
    }
    fn to_i64(&self) -> i64 {
        self.timestamp_micros()
    }
    fn to_f64_val(&self) -> f64 {
        self.timestamp_micros() as f64
    }
}

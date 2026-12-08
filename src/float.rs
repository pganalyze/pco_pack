use super::*;

/// Internal reader for float columns that may have been serialized with or without rounding.
/// Used by f64/f32/half::f16 PcoSerde impls to transparently handle float_round encoding while keeping
/// FloatRoundStorage private. The filter logic uses the appropriate comparison strategy based on format.
#[derive(Clone, Debug)]
pub enum FloatReader<T> {
    Raw {
        values: Arc<[T]>,
    },
    /// Data stored as rounded i64s with given decimal precision (float_round > 0).
    Rounded {
        decimals: u8,
        values: Arc<[i64]>,
    },
}

impl<T> Default for FloatReader<T> {
    fn default() -> Self {
        Self::Raw { values: Arc::new([]) }
    }
}

/// Decode a legacy pco_store `float_round` column: a bare pco stream of
/// i64s scaled by `10^decimals`, with the rounding known only to the
/// caller. Callers gate on a headerless body at the blob front, a shape
/// modern writers never emit. `Ok(None)` means "not legacy": the caller's
/// coercion path handles the body instead.
fn legacy_scaled_reader<T>(src: &mut Cursor<&[u8]>, float_round: u32) -> anyhow::Result<Option<FloatReader<T>>> {
    let buf = *src.get_ref();
    let pos = src.position() as usize;
    anyhow::ensure!(
        float_round <= float_round::MAX_FLOAT_ROUND_PRECISION,
        "corrupt float_round decimals {float_round}"
    );
    if buf.get(pos) != Some(&bounds::PCO_STREAM_MAGIC) {
        return Ok(None);
    }
    // The legacy codegen compressed Vec<i64> and pco headers record the
    // input's logical type, so a legacy stream always declares I64.
    if pco_util::peek_number_type(buf, pos) != Some(pco::data_types::NumberType::I64) {
        return Ok(None);
    }
    let values = pco_util::decompress::<i64>(src)?;
    Ok(Some(FloatReader::Rounded { decimals: float_round as u8, values: values.into() }))
}

impl PcoSerde for half::f16 {
    type Writer = NumberWriter<half::f16>;
    type Reader = FloatReader<half::f16>;

    fn type_desc() -> TypeDesc {
        TypeDesc::F16
    }

    const HAS_BOUNDS_HEADER: bool = true;

    fn write(data: Vec<half::f16>, float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
        let config = pco_util::config();
        let rounded =
            (float_round > 0).then(|| bounds::round_to_i64(data.iter().map(|v| v.to_f64()), float_round)).flatten();
        if let Some(rounded) = rounded {
            let (min, max) = bounds::fold_int_bounds(&rounded)
                .map(|(min, max)| {
                    (float_round::unround_float(min, float_round), float_round::unround_float(max, float_round))
                })
                .unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let body = pco::standalone::simple_compress(&rounded, &config)?;
            let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + 2 + body.len());
            bounds::push_float_bounds(&mut out, bounds::BoundsKind::F16, min, max, float_round as u8, false);
            out.push(float_round::FLOAT_ROUND_MAGIC);
            out.push(float_round as u8);
            out.extend_from_slice(&body);
            Ok(out)
        } else {
            // Fallback rounding for columns the i64 path cannot hold: math in
            // f64 to match its arithmetic, -0.0 collapsed to its signless zero.
            let data: Vec<half::f16> = if float_round > 0 {
                let scale = 10i64.pow(float_round) as f64;
                data.into_iter()
                    .map(|v| {
                        let scaled = v.to_f64() * scale;
                        if !scaled.is_finite() {
                            return v;
                        }
                        let r = scaled.round() / scale;
                        half::f16::from_f64(if r == 0.0 { 0.0 } else { r })
                    })
                    .collect()
            } else {
                data
            };
            let (range, has_nan) = bounds::fold_float_bounds(data.iter().map(|v| v.to_f64()));
            let (min, max) = range.unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let body = pco::standalone::simple_compress(&data, &config)?;
            let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + body.len());
            bounds::push_float_bounds(&mut out, bounds::BoundsKind::F16, min, max, 0, has_nan);
            out.extend_from_slice(&body);
            Ok(out)
        }
    }

    fn read(src: &mut Cursor<&[u8]>, float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Self::Reader> {
        let buf = *src.get_ref();
        let mut pos = src.position() as usize;
        if pos >= buf.len() {
            return Ok(FloatReader::Raw { values: Vec::new().into() });
        }
        pos = bounds::strip_prefix(buf, pos);
        src.set_position(pos as u64);
        if pos >= buf.len() {
            return Ok(FloatReader::Raw { values: Vec::new().into() });
        }
        // Detect format: if the first body byte is FLOAT_ROUND_MAGIC, it's
        // float_round format. Store as Rounded variant so filters can apply
        // tolerance-based matching.
        // `float_round` is compile-time capped, so an out-of-range decimals byte
        // is corruption: reject instead of letting `unround_float` overflow.
        if buf[pos] == float_round::FLOAT_ROUND_MAGIC && buf.len() > pos + 1 {
            let decimals = buf[pos + 1];
            anyhow::ensure!(
                decimals as u32 <= float_round::MAX_FLOAT_ROUND_PRECISION,
                "corrupt float_round decimals {decimals}"
            );
            src.set_position((pos + 2) as u64);
            let i64_vals = pco_util::decompress::<i64>(src)?;
            return Ok(FloatReader::Rounded { decimals, values: i64_vals.into() });
        }
        if float_round > 0
            && pos == 0
            && let Some(reader) = legacy_scaled_reader::<half::f16>(src, float_round)?
        {
            return Ok(reader);
        }
        let vals = pco_util::decompress_as::<half::f16>(src)?;
        Ok(FloatReader::Raw { values: vals.into() })
    }

    fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
        bounds::float_bounds_excludes(compressed, filter, bounds::BoundsKind::F16)
    }

    fn reader_len(reader: &mut Self::Reader) -> anyhow::Result<usize> {
        match reader {
            FloatReader::Raw { values } => Ok(values.len()),
            FloatReader::Rounded { values, .. } => Ok(values.len()),
        }
    }

    fn get(reader: &mut Self::Reader, index: usize) -> anyhow::Result<Option<Self>> {
        match reader {
            FloatReader::Raw { values } => Ok(values.get(index).copied()),
            FloatReader::Rounded { decimals, values } => {
                Ok(values.get(index).map(|&v| half::f16::from_f64(float_round::unround_float(v, *decimals as u32))))
            }
        }
    }

    fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> anyhow::Result<()> {
        match reader {
            FloatReader::Raw { values } => gather_mask_copy(values, mask, out),
            FloatReader::Rounded { decimals, values } => {
                out.reserve(mask.count_ones().saturating_sub(out.len()));
                for_each_set_bit(mask, |index| {
                    out.push(
                        values
                            .get(index)
                            .map(|&v| half::f16::from_f64(float_round::unround_float(v, *decimals as u32)))
                            .unwrap_or_default(),
                    );
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

impl PcoFilter for half::f16 {
    fn filter_bulk(reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        match reader {
            FloatReader::Raw { values } => match filter {
                Filter::F64(value) => {
                    let target = *value;
                    matches.build_with_and(values, move |&val| (val.to_f64() - target).abs() < f64::EPSILON)
                }
                Filter::Range(range) => {
                    let start = *range.start() as f64;
                    let end = *range.end() as f64;
                    matches.build_with_and(values, move |&val| {
                        let v = val.to_f64();
                        v >= start && v <= end
                    })
                }
                Filter::FloatRange(range) => matches.build_with_and(values, move |&val| {
                    let v = val.to_f64();
                    v >= *range.start() && v <= *range.end()
                }),
                Filter::InclusionF64(targets) => {
                    let vals = targets.as_slice();
                    matches.build_with_and(values, move |&val| {
                        vals.iter().any(|v| (val.to_f64() - *v).abs() < f64::EPSILON)
                    })
                }
                _ => unreachable!("unsupported f16 filter: {filter:?}"),
            },
            FloatReader::Rounded { decimals, values } => {
                let eps = 0.5_f64 / (10i64.pow(*decimals as u32) as f64);
                match filter {
                    Filter::F64(target) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            (unrounded - target).abs() < eps
                        });
                    }
                    Filter::Range(range) => {
                        let start = *range.start() as f64;
                        let end = *range.end() as f64;
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            unrounded >= start && unrounded <= end
                        });
                    }
                    Filter::FloatRange(range) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            unrounded >= *range.start() && unrounded <= *range.end()
                        });
                    }
                    Filter::InclusionF64(targets) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            targets.iter().any(|t| (unrounded - t).abs() < eps)
                        });
                    }
                    _ => unreachable!("unsupported f16 filter: {filter:?}"),
                }
            }
        }
        Ok(())
    }

    fn filter_nested(
        _reader: &mut Self::Reader, _path: &[usize], _filter: &Filter, _matches: &mut FilterMask,
    ) -> Result<()> {
        unreachable!("filter_nested not supported for f16");
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        match filter {
            Filter::F64(target) => (value.to_f64() - target).abs() < f64::EPSILON,
            Filter::Range(range) => {
                let start = *range.start() as f64;
                let end = *range.end() as f64;
                let v = value.to_f64();
                v >= start && v <= end
            }
            Filter::FloatRange(range) => {
                let v = value.to_f64();
                v >= *range.start() && v <= *range.end()
            }
            Filter::InclusionF64(values) => {
                let fval = value.to_f64();
                values.iter().any(|v| (fval - v).abs() < f64::EPSILON)
            }
            _ => false,
        }
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> ::anyhow::Result<ResolvedFilter> {
        if !path.is_empty() {
            return Err(::anyhow::anyhow!("Field '{}' is a numeric leaf and cannot contain nested path", path));
        }
        if let serde_json::Value::Object(obj) = json
            && let (Some(start_val), Some(end_val)) = (obj.get("start"), obj.get("end"))
        {
            let start = start_val
                .as_f64()
                .with_context(|| format!("Range start must be a number, got {}", json_type_name(start_val)))?;
            let end = end_val
                .as_f64()
                .with_context(|| format!("Range end must be a number, got {}", json_type_name(end_val)))?;
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::FloatRange(start..=end) });
        }
        if let serde_json::Value::Array(arr) = json {
            let floats: Vec<f64> = arr.iter().filter_map(|v| v.as_f64()).collect();
            if floats.len() == arr.len() {
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionF64(floats) });
            }
        }
        let value =
            json_to_f64(json).with_context(|| format!("Expected numeric value, got {}", json_type_name(json)))?;
        Ok(ResolvedFilter { path: vec![0], filter: Filter::F64(value) })
    }
}

impl PcoSerde for f32 {
    type Writer = NumberWriter<f32>;
    type Reader = FloatReader<f32>;

    fn type_desc() -> TypeDesc {
        TypeDesc::F32
    }

    const HAS_BOUNDS_HEADER: bool = true;

    fn write(data: Vec<f32>, float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
        let config = pco_util::config();
        let rounded =
            (float_round > 0).then(|| bounds::round_to_i64(data.iter().map(|v| *v as f64), float_round)).flatten();
        if let Some(rounded) = rounded {
            let (min, max) = bounds::fold_int_bounds(&rounded)
                .map(|(min, max)| {
                    (float_round::unround_float(min, float_round), float_round::unround_float(max, float_round))
                })
                .unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let body = pco::standalone::simple_compress(&rounded, &config)?;
            let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + 2 + body.len());
            bounds::push_float_bounds(&mut out, bounds::BoundsKind::F32, min, max, float_round as u8, false);
            out.push(float_round::FLOAT_ROUND_MAGIC);
            out.push(float_round as u8);
            out.extend_from_slice(&body);
            Ok(out)
        } else {
            // Fallback rounding for columns the i64 path cannot hold: math in
            // f64 to match its arithmetic, -0.0 collapsed to its signless zero.
            let data: Vec<f32> = if float_round > 0 {
                let scale = 10i64.pow(float_round) as f64;
                data.into_iter()
                    .map(|v| {
                        let scaled = v as f64 * scale;
                        if !scaled.is_finite() {
                            return v;
                        }
                        let r = scaled.round() / scale;
                        (if r == 0.0 { 0.0 } else { r }) as f32
                    })
                    .collect()
            } else {
                data
            };
            let (range, has_nan) = bounds::fold_float_bounds(data.iter().map(|v| *v as f64));
            let (min, max) = range.unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let body = pco::standalone::simple_compress(&data, &config)?;
            let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + body.len());
            bounds::push_float_bounds(&mut out, bounds::BoundsKind::F32, min, max, 0, has_nan);
            out.extend_from_slice(&body);
            Ok(out)
        }
    }

    fn read(src: &mut Cursor<&[u8]>, float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Self::Reader> {
        let buf = *src.get_ref();
        let mut pos = src.position() as usize;
        if pos >= buf.len() {
            return Ok(FloatReader::Raw { values: Vec::new().into() });
        }
        pos = bounds::strip_prefix(buf, pos);
        src.set_position(pos as u64);
        if pos >= buf.len() {
            return Ok(FloatReader::Raw { values: Vec::new().into() });
        }
        if buf[pos] == float_round::FLOAT_ROUND_MAGIC && buf.len() > pos + 1 {
            let decimals = buf[pos + 1];
            anyhow::ensure!(
                decimals as u32 <= float_round::MAX_FLOAT_ROUND_PRECISION,
                "corrupt float_round decimals {decimals}"
            );
            src.set_position((pos + 2) as u64);
            let i64_vals = pco_util::decompress::<i64>(src)?;
            return Ok(FloatReader::Rounded { decimals, values: i64_vals.into() });
        }
        if float_round > 0
            && pos == 0
            && let Some(reader) = legacy_scaled_reader::<f32>(src, float_round)?
        {
            return Ok(reader);
        }
        let vals = pco_util::decompress_as::<f32>(src)?;
        Ok(FloatReader::Raw { values: vals.into() })
    }

    fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
        bounds::float_bounds_excludes(compressed, filter, bounds::BoundsKind::F32)
    }

    fn reader_len(reader: &mut Self::Reader) -> anyhow::Result<usize> {
        match reader {
            FloatReader::Raw { values } => Ok(values.len()),
            FloatReader::Rounded { values, .. } => Ok(values.len()),
        }
    }

    fn get(reader: &mut Self::Reader, index: usize) -> anyhow::Result<Option<Self>> {
        match reader {
            FloatReader::Raw { values } => Ok(values.get(index).copied()),
            FloatReader::Rounded { decimals, values } => {
                Ok(values.get(index).map(|&v| float_round::unround_float(v, *decimals as u32) as f32))
            }
        }
    }

    fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> anyhow::Result<()> {
        match reader {
            FloatReader::Raw { values } => gather_mask_copy(values, mask, out),
            FloatReader::Rounded { decimals, values } => {
                out.reserve(mask.count_ones().saturating_sub(out.len()));
                for_each_set_bit(mask, |index| {
                    out.push(
                        values
                            .get(index)
                            .map(|&v| float_round::unround_float(v, *decimals as u32) as f32)
                            .unwrap_or_default(),
                    );
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

impl PcoFilter for f32 {
    fn filter_bulk(reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        match reader {
            FloatReader::Raw { values } => match filter {
                Filter::F64(value) => {
                    let target = *value;
                    matches.build_with_and(values, move |&val| (val as f64 - target).abs() < f64::EPSILON)
                }
                Filter::Range(range) => {
                    let start = *range.start() as f32;
                    let end = *range.end() as f32;
                    matches.build_with_and(values, move |&val| val >= start && val <= end)
                }
                Filter::FloatRange(range) => {
                    let start = *range.start() as f32;
                    let end = *range.end() as f32;
                    matches.build_with_and(values, move |&val| val >= start && val <= end)
                }
                Filter::InclusionF64(targets) => {
                    let vals = targets.as_slice();
                    matches
                        .build_with_and(values, move |&val| vals.iter().any(|v| (val as f64 - *v).abs() < f64::EPSILON))
                }
                _ => unreachable!("unsupported f32 filter: {filter:?}"),
            },
            FloatReader::Rounded { decimals, values } => {
                let eps = 0.5_f64 / (10i64.pow(*decimals as u32) as f64);
                match filter {
                    Filter::F64(target) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            (unrounded - target).abs() < eps
                        });
                    }
                    Filter::Range(range) => {
                        let start = *range.start() as f64;
                        let end = *range.end() as f64;
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            unrounded >= start && unrounded <= end
                        });
                    }
                    Filter::FloatRange(range) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            unrounded >= *range.start() && unrounded <= *range.end()
                        });
                    }
                    Filter::InclusionF64(targets) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            targets.iter().any(|t| (unrounded - t).abs() < eps)
                        });
                    }
                    _ => unreachable!("unsupported f32 filter: {filter:?}"),
                }
            }
        }
        Ok(())
    }

    fn filter_nested(
        _reader: &mut Self::Reader, _path: &[usize], _filter: &Filter, _matches: &mut FilterMask,
    ) -> Result<()> {
        unreachable!("filter_nested not supported for f32");
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        match filter {
            Filter::F64(target) => (*value as f64 - target).abs() < f64::EPSILON,
            Filter::Range(range) => {
                let start = *range.start() as f32;
                let end = *range.end() as f32;
                *value >= start && *value <= end
            }
            Filter::FloatRange(range) => {
                let start = *range.start() as f32;
                let end = *range.end() as f32;
                *value >= start && *value <= end
            }
            Filter::InclusionF64(values) => {
                let fval = *value as f64;
                values.iter().any(|v| (fval - v).abs() < f64::EPSILON)
            }
            _ => false,
        }
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> ::anyhow::Result<ResolvedFilter> {
        if !path.is_empty() {
            return Err(::anyhow::anyhow!("Field '{}' is a numeric leaf and cannot contain nested path", path));
        }
        if let serde_json::Value::Object(obj) = json
            && let (Some(start_val), Some(end_val)) = (obj.get("start"), obj.get("end"))
        {
            let start = start_val
                .as_f64()
                .with_context(|| format!("Range start must be a number, got {}", json_type_name(start_val)))?;
            let end = end_val
                .as_f64()
                .with_context(|| format!("Range end must be a number, got {}", json_type_name(end_val)))?;
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::FloatRange(start..=end) });
        }
        if let serde_json::Value::Array(arr) = json {
            let floats: Vec<f64> = arr.iter().filter_map(|v| v.as_f64()).collect();
            if floats.len() == arr.len() {
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionF64(floats) });
            }
        }
        let value =
            json_to_f64(json).with_context(|| format!("Expected numeric value, got {}", json_type_name(json)))?;
        Ok(ResolvedFilter { path: vec![0], filter: Filter::F64(value) })
    }
}

impl PcoSerde for f64 {
    type Writer = NumberWriter<f64>;
    type Reader = FloatReader<f64>;

    fn type_desc() -> TypeDesc {
        TypeDesc::F64
    }

    const HAS_BOUNDS_HEADER: bool = true;

    fn write(data: Vec<f64>, float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
        let config = pco_util::config();
        let rounded = (float_round > 0).then(|| bounds::round_to_i64(data.iter().copied(), float_round)).flatten();
        if let Some(rounded) = rounded {
            let (min, max) = bounds::fold_int_bounds(&rounded)
                .map(|(min, max)| {
                    (float_round::unround_float(min, float_round), float_round::unround_float(max, float_round))
                })
                .unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let body = pco::standalone::simple_compress(&rounded, &config)?;
            let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + 2 + body.len());
            bounds::push_float_bounds(&mut out, bounds::BoundsKind::F64, min, max, float_round as u8, false);
            out.push(float_round::FLOAT_ROUND_MAGIC);
            out.push(float_round as u8);
            out.extend_from_slice(&body);
            Ok(out)
        } else {
            // Fallback rounding for columns the i64 path cannot hold: math in
            // f64 to match its arithmetic, -0.0 collapsed to its signless zero.
            let data: Vec<f64> = if float_round > 0 {
                let scale = 10i64.pow(float_round) as f64;
                data.into_iter()
                    .map(|v| {
                        let scaled = v * scale;
                        if !scaled.is_finite() {
                            return v;
                        }
                        let r = scaled.round() / scale;
                        if r == 0.0 { 0.0 } else { r }
                    })
                    .collect()
            } else {
                data
            };
            let (range, has_nan) = bounds::fold_float_bounds(data.iter().copied());
            let (min, max) = range.unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let body = pco::standalone::simple_compress(&data, &config)?;
            let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + body.len());
            bounds::push_float_bounds(&mut out, bounds::BoundsKind::F64, min, max, 0, has_nan);
            out.extend_from_slice(&body);
            Ok(out)
        }
    }

    fn read(src: &mut Cursor<&[u8]>, float_round: u32, _time_round: chrono::Duration) -> anyhow::Result<Self::Reader> {
        let buf = *src.get_ref();
        let mut pos = src.position() as usize;
        if pos >= buf.len() {
            return Ok(FloatReader::Raw { values: Vec::new().into() });
        }
        pos = bounds::strip_prefix(buf, pos);
        src.set_position(pos as u64);
        if pos >= buf.len() {
            return Ok(FloatReader::Raw { values: Vec::new().into() });
        }
        if buf[pos] == float_round::FLOAT_ROUND_MAGIC && buf.len() > pos + 1 {
            let decimals = buf[pos + 1];
            anyhow::ensure!(
                decimals as u32 <= float_round::MAX_FLOAT_ROUND_PRECISION,
                "corrupt float_round decimals {decimals}"
            );
            src.set_position((pos + 2) as u64);
            let i64_vals = pco_util::decompress::<i64>(src)?;
            return Ok(FloatReader::Rounded { decimals, values: i64_vals.into() });
        }
        if float_round > 0
            && pos == 0
            && let Some(reader) = legacy_scaled_reader::<f64>(src, float_round)?
        {
            return Ok(reader);
        }
        let vals = pco_util::decompress_as::<f64>(src)?;
        Ok(FloatReader::Raw { values: vals.into() })
    }

    fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
        bounds::float_bounds_excludes(compressed, filter, bounds::BoundsKind::F64)
    }

    fn reader_len(reader: &mut Self::Reader) -> anyhow::Result<usize> {
        match reader {
            FloatReader::Raw { values } => Ok(values.len()),
            FloatReader::Rounded { values, .. } => Ok(values.len()),
        }
    }

    fn get(reader: &mut Self::Reader, index: usize) -> anyhow::Result<Option<Self>> {
        match reader {
            FloatReader::Raw { values } => Ok(values.get(index).copied()),
            FloatReader::Rounded { decimals, values } => {
                Ok(values.get(index).map(|&v| float_round::unround_float(v, *decimals as u32)))
            }
        }
    }

    fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> anyhow::Result<()> {
        match reader {
            FloatReader::Raw { values } => gather_mask_copy(values, mask, out),
            FloatReader::Rounded { decimals, values } => {
                out.reserve(mask.count_ones().saturating_sub(out.len()));
                for_each_set_bit(mask, |index| {
                    out.push(
                        values.get(index).map(|&v| float_round::unround_float(v, *decimals as u32)).unwrap_or_default(),
                    );
                    Ok(())
                })?;
            }
        }
        Ok(())
    }
}

impl PcoFilter for f64 {
    fn filter_bulk(reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        match reader {
            FloatReader::Raw { values } => match filter {
                Filter::F64(value) => {
                    let target = *value;
                    matches.build_with_and(values, move |&val| val == target)
                }
                Filter::Range(range) => {
                    let start = *range.start() as f64;
                    let end = *range.end() as f64;
                    matches.build_with_and(values, move |&val| val >= start && val <= end)
                }
                Filter::FloatRange(range) => {
                    let start = *range.start();
                    let end = *range.end();
                    matches.build_with_and(values, move |&val| val >= start && val <= end)
                }
                Filter::InclusionF64(targets) => {
                    let vals = targets.as_slice();
                    matches.build_with_and(values, move |&val| vals.iter().any(|v| (val - v).abs() < f64::EPSILON))
                }
                _ => unreachable!("unsupported f64 filter: {filter:?}"),
            },
            FloatReader::Rounded { decimals, values } => {
                let eps = 0.5_f64 / (10i64.pow(*decimals as u32) as f64);
                match filter {
                    Filter::F64(target) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            (unrounded - target).abs() < eps
                        });
                    }
                    Filter::Range(range) => {
                        let start = *range.start() as f64;
                        let end = *range.end() as f64;
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            unrounded >= start && unrounded <= end
                        });
                    }
                    Filter::FloatRange(range) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            unrounded >= *range.start() && unrounded <= *range.end()
                        });
                    }
                    Filter::InclusionF64(targets) => {
                        matches.build_with_and(values, move |&val| {
                            let unrounded = float_round::unround_float(val, *decimals as u32);
                            targets.iter().any(|t| (unrounded - t).abs() < eps)
                        });
                    }
                    _ => unreachable!("unsupported f64 filter: {filter:?}"),
                }
            }
        }
        Ok(())
    }

    fn filter_nested(
        _reader: &mut Self::Reader, _path: &[usize], _filter: &Filter, _matches: &mut FilterMask,
    ) -> Result<()> {
        unreachable!("filter_nested not supported for f64");
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        match filter {
            Filter::F64(target) => *value == *target,
            Filter::Range(range) => {
                let start = *range.start() as f64;
                let end = *range.end() as f64;
                *value >= start && *value <= end
            }
            Filter::FloatRange(range) => *value >= *range.start() && *value <= *range.end(),
            Filter::InclusionF64(values) => values.iter().any(|v| (*value - v).abs() < f64::EPSILON),
            _ => false,
        }
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> ::anyhow::Result<ResolvedFilter> {
        if !path.is_empty() && !path.chars().all(|c| c.is_ascii_digit()) {
            return Err(::anyhow::anyhow!("Field '{}' is a numeric leaf and cannot contain nested path", path));
        }
        if let serde_json::Value::Object(obj) = json
            && let (Some(start_val), Some(end_val)) = (obj.get("start"), obj.get("end"))
        {
            let start = start_val
                .as_f64()
                .with_context(|| format!("Range start must be a number, got {}", json_type_name(start_val)))?;
            let end = end_val
                .as_f64()
                .with_context(|| format!("Range end must be a number, got {}", json_type_name(end_val)))?;
            return Ok(ResolvedFilter { path: vec![0], filter: Filter::FloatRange(start..=end) });
        }
        if let serde_json::Value::Array(arr) = json {
            let floats: Vec<f64> = arr.iter().filter_map(|v| v.as_f64()).collect();
            if floats.len() == arr.len() {
                return Ok(ResolvedFilter { path: vec![0], filter: Filter::InclusionF64(floats) });
            }
        }
        let value =
            json_to_f64(json).with_context(|| format!("Expected numeric value, got {}", json_type_name(json)))?;
        Ok(ResolvedFilter { path: vec![0], filter: Filter::F64(value) })
    }
}

impl CoercibleNumber for half::f16 {
    #[inline]
    fn coerce_from(filter: &Filter) -> Self {
        if let Filter::F64(val) = filter {
            half::f16::from_f64(*val)
        } else {
            unreachable!("unsupported filter variant {:?} for f16", filter)
        }
    }

    #[inline]
    fn coerce_from_int(val: i64) -> Self {
        half::f16::from_f64(val as f64)
    }

    #[inline]
    fn coerce_from_u64(val: u64) -> Self {
        half::f16::from_f64(val as f64)
    }

    #[inline]
    fn coerce_from_float(val: f64) -> Self {
        half::f16::from_f64(val)
    }
}

impl RangeCoercibleNumber for half::f16 {
    #[inline]
    fn range_bounds() -> (i64, i64) {
        (i64::MIN, i64::MAX)
    }
    #[inline]
    fn to_i64(&self) -> i64 {
        self.to_f64() as i64
    }
    #[inline]
    fn to_f64_val(&self) -> f64 {
        self.to_f64()
    }
}

macro_rules! impl_coercible_float {
    ($t:ty) => {
        impl CoercibleNumber for $t {
            #[inline]
            fn coerce_from(filter: &Filter) -> Self {
                if let Filter::F64(val) = filter {
                    *val as Self // Floating-point downcast
                } else {
                    unreachable!("unsupported filter variant {:?} for float type", filter)
                }
            }

            #[inline]
            fn coerce_from_int(val: i64) -> Self {
                val as Self
            }

            #[inline]
            fn coerce_from_u64(val: u64) -> Self {
                // Use f64 intermediate to avoid wrapping through i64
                val as f64 as Self
            }

            #[inline]
            fn coerce_from_float(val: f64) -> Self {
                val as Self
            }
        }

        impl RangeCoercibleNumber for $t {
            #[inline]
            fn range_bounds() -> (i64, i64) {
                (i64::MIN, i64::MAX)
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
impl_coercible_float!(f32);
impl_coercible_float!(f64);

fn json_to_f64(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
}
